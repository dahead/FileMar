//! Full-text search: finds files containing a text (case-insensitive substring, no wildcards) and reports
//! the first matching line. Skipped: cloud-only files, empty files, files over 50 MB, binary files
//! (NUL in the first 4 KB, unless UTF-16) and known binary formats by extension. Lines are read in pieces of
//! 64 KB, so a search thread holds a few hundred KB however long a file's lines are.

use super::scan::{Needle, Scanner, Utf16Reader};
use super::{SearchOptions, walk};
use crate::control::Control;
use crate::dir_reader::DirReader;
use crate::listing::{ATTR_DIRECTORY, ATTR_OFFLINE, ATTR_RECALL_ON_DATA_ACCESS, ItemMeta};
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, mpsc};

const MAX_FILE_SIZE: u64 = 50 << 20;
const BINARY_PROBE: usize = 4096;
const SNIPPET_CHARS: usize = 200;
const SNIPPET_LEAD: usize = 60;

const SKIPPED_EXTENSIONS: &[&str] = &[
    "exe",
    "dll",
    "sys",
    "msi",
    "msp",
    "cab",
    "zip",
    "7z",
    "rar",
    "gz",
    "tar",
    "iso",
    "vhd",
    "vhdx",
    "wim",
    "jpg",
    "jpeg",
    "png",
    "gif",
    "bmp",
    "ico",
    "webp",
    "heic",
    "tif",
    "tiff",
    "mp3",
    "mp4",
    "wav",
    "avi",
    "mkv",
    "mov",
    "wmv",
    "pdf",
    "docx",
    "xlsx",
    "pptx",
    "doc",
    "xls",
    "ppt",
    "pst",
    "ost",
    "mdb",
    "accdb",
    "db",
    "pdb",
    "obj",
    "lib",
    "bin",
    "dat",
    "pak",
    "ttf",
    "otf",
    "woff",
    "woff2",
    "class",
    "jar",
    "pyc",
    "intunewin",
    "so",
    "o",
    "a",
    "xz",
    "zst",
    "bz2",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentHit {
    pub path: PathBuf,
    /// Metadata of the file as seen while walking.
    pub meta: ItemMeta,
    /// 1-based number of the first matching line.
    pub line: usize,
    /// The trimmed line, shortened to a window around the match if it is long.
    pub snippet: String,
}

/// Searches the files below `root` for `term` with several worker threads (half the cores, 2..=8). Hits
/// arrive in `on_hit` from the worker threads; returns the number of hits.
pub fn content_search(
    root: &Path,
    term: &str,
    reader: &dyn DirReader,
    options: &SearchOptions,
    control: &Control,
    on_hit: &(dyn Fn(ContentHit) + Sync),
) -> usize {
    content_search_where(root, term, reader, options, control, &mut |_, _, _| true, on_hit)
}

/// [`content_search`] of only the files `accept` takes (folder, name, metadata; called on the walking thread for
/// every entry, folders included, so it can also report progress).
pub fn content_search_where(
    root: &Path,
    term: &str,
    reader: &dyn DirReader,
    options: &SearchOptions,
    control: &Control,
    accept: &mut dyn FnMut(&Path, &OsStr, &ItemMeta) -> bool,
    on_hit: &(dyn Fn(ContentHit) + Sync),
) -> usize {
    let term = term.trim().to_lowercase();
    if term.is_empty() {
        return 0;
    }
    let needle = Needle::new(&term);
    let workers = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(2, 8));
    let hits = AtomicUsize::new(0);
    let (tx, rx) = mpsc::sync_channel::<(PathBuf, ItemMeta)>(1024);
    let rx = Mutex::new(rx);
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                let mut scanner = Scanner::default();
                loop {
                    let Ok((path, meta)) = rx.lock().unwrap_or_else(|e| e.into_inner()).recv() else { return };
                    if control.is_cancelled() || hits.load(Ordering::Relaxed) >= options.max_results {
                        continue; // drain the queue so the walker can finish
                    }
                    if let Ok(Some((line, snippet))) = find_with(&path, &needle, &mut scanner)
                        && hits.fetch_add(1, Ordering::Relaxed) < options.max_results
                    {
                        on_hit(ContentHit { path, meta, line, snippet });
                    }
                }
            });
        }
        walk(root, reader, options, control, &mut |dir, name, meta| {
            let accepted = accept(dir, name, meta);
            let candidate = accepted
                && meta.attrs & (ATTR_DIRECTORY | ATTR_OFFLINE | ATTR_RECALL_ON_DATA_ACCESS) == 0
                && meta.size > 0
                && meta.size <= MAX_FILE_SIZE
                && !has_skipped_extension(name.to_string_lossy().as_ref());
            if candidate && tx.send((dir.join(name), *meta)).is_err() {
                return false;
            }
            hits.load(Ordering::Relaxed) < options.max_results
        });
        drop(tx);
    });
    hits.load(Ordering::Relaxed).min(options.max_results)
}

fn has_skipped_extension(name: &str) -> bool {
    match name.rfind('.') {
        Some(p) if p > 0 => {
            let ext = &name[p + 1..];
            SKIPPED_EXTENSIONS.iter().any(|s| s.eq_ignore_ascii_case(ext))
        }
        _ => false,
    }
}

/// First line of `path` containing `term_lower` (lowercase), as (1-based line number, snippet).
/// `Ok(None)` for binary files and files without a match.
pub fn find_in_file(path: &Path, term_lower: &str) -> io::Result<Option<(usize, String)>> {
    find_with(path, &Needle::new(term_lower), &mut Scanner::default())
}

/// [`find_in_file`] with a prepared needle and the buffers of the calling thread.
fn find_with(path: &Path, needle: &Needle, scanner: &mut Scanner) -> io::Result<Option<(usize, String)>> {
    let mut file = BufReader::with_capacity(64 * 1024, File::open(path)?);
    let head = file.fill_buf()?;
    if head.starts_with(&[0xFF, 0xFE]) || head.starts_with(&[0xFE, 0xFF]) {
        let big_endian = head[0] == 0xFE;
        file.consume(2);
        return scanner.find(&mut Utf16Reader::new(file, big_endian), needle);
    }
    if memchr::memchr(0, &head[..head.len().min(BINARY_PROBE)]).is_some() {
        return Ok(None);
    }
    if head.starts_with(&[0xEF, 0xBB, 0xBF]) {
        file.consume(3);
    }
    scanner.find(&mut file, needle)
}

/// The line, or for lines over 200 characters a 200-character window starting 60 before the match.
pub fn snippet(line: &str, term_lower: &str) -> String {
    let count = line.chars().count();
    if count <= SNIPPET_CHARS {
        return line.to_owned();
    }
    let lowered = line.to_lowercase();
    let match_char = lowered.find(term_lower).map_or(0, |byte| lowered[..byte].chars().count());
    let start = match_char.saturating_sub(SNIPPET_LEAD).min(count - SNIPPET_CHARS);
    let window: String = line.chars().skip(start).take(SNIPPET_CHARS).collect();
    let prefix = if start > 0 { "…" } else { "" };
    let suffix = if start + SNIPPET_CHARS < count { "…" } else { "" };
    format!("{prefix}{window}{suffix}")
}
