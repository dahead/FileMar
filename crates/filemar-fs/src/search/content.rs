//! Full-text search: finds files containing a text (case-insensitive substring, no wildcards) and reports
//! the first matching line. Skipped: cloud-only files, empty files, files over 50 MB, binary files
//! (NUL in the first 4 KB, unless UTF-16) and known binary formats by extension. Lines are read in pieces of
//! 64 KB, so a search thread holds a few hundred KB however long a file's lines are.

use super::scan::{Needle, Scanner, Utf16Reader};
use super::{SearchOptions, Searched, walk};
use crate::control::Control;
use crate::listing::DirReader;
use crate::listing::{CloudState, ItemMeta};
use crate::path::LocalPath;
use std::ffi::OsStr;
use std::fmt;
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, mpsc};

const MAX_FILE_SIZE: u64 = 50 << 20;
const BINARY_PROBE: usize = 4096;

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

/// The first line of a file that contains the searched text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineMatch {
    /// 1-based line number.
    pub line: NonZeroUsize,
    /// The trimmed line, shortened to a window around the match if it is long.
    pub snippet: String,
}

/// As shown in the search results: `12: the line`.
impl fmt::Display for LineMatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.line, self.snippet)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentHit {
    pub path: LocalPath,
    /// Metadata of the file as seen while walking.
    pub meta: ItemMeta,
    pub found: LineMatch,
}

/// Searches the files below `root` for `term` with several worker threads (half the cores, 2..=8). Hits
/// arrive in `on_hit` from the worker threads; returns their number and the folders that could not be read.
pub fn content_search(
    root: &LocalPath,
    term: &str,
    reader: &dyn DirReader,
    options: &SearchOptions,
    control: &Control,
    on_hit: &(dyn Fn(ContentHit) + Sync),
) -> Searched {
    content_search_where(root, term, reader, options, control, &mut |_, _, _| true, on_hit)
}

/// [`content_search`] of only the files `accept` takes (folder, name, metadata; called on the walking thread for
/// every entry, folders included, so it can also report progress).
pub fn content_search_where(
    root: &LocalPath,
    term: &str,
    reader: &dyn DirReader,
    options: &SearchOptions,
    control: &Control,
    accept: &mut dyn FnMut(&LocalPath, &OsStr, &ItemMeta) -> bool,
    on_hit: &(dyn Fn(ContentHit) + Sync),
) -> Searched {
    let term = term.trim().to_lowercase();
    if term.is_empty() {
        return Searched::default();
    }
    let needle = Needle::new(&term);
    let workers = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(2, 8));
    let hits = AtomicUsize::new(0);
    let (tx, rx) = mpsc::sync_channel::<(LocalPath, ItemMeta)>(1024);
    let rx = Mutex::new(rx);
    let unreadable = std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                let mut scanner = Scanner::default();
                loop {
                    let Ok((path, meta)) = rx.lock().unwrap_or_else(|e| e.into_inner()).recv() else { return };
                    // Waits while the search is paused.
                    if control.checkpoint().is_err() || hits.load(Ordering::Relaxed) >= options.max_results {
                        continue; // drain the queue so the walker can finish
                    }
                    if let Ok(Some(found)) = find_with(&path, &needle, &mut scanner)
                        && hits.fetch_add(1, Ordering::Relaxed) < options.max_results
                    {
                        on_hit(ContentHit { path, meta, found });
                    }
                }
            });
        }
        let unreadable = walk(root, reader, options, control, &mut |dir, name, meta| {
            let accepted = accept(dir, name, meta);
            let candidate = accepted
                && !meta.kind.is_folder()
                && meta.attrs.cloud_state() != CloudState::OnlineOnly
                && meta.size > 0
                && meta.size <= MAX_FILE_SIZE
                && !has_skipped_extension(name.to_string_lossy().as_ref());
            if candidate && tx.send((dir.join(name), *meta)).is_err() {
                return false;
            }
            hits.load(Ordering::Relaxed) < options.max_results
        });
        drop(tx);
        unreadable
    });
    Searched { hits: hits.load(Ordering::Relaxed).min(options.max_results), unreadable }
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

/// First line of `path` containing `term_lower` (lowercase). `Ok(None)` for binary files and files without a match.
pub fn find_in_file(path: &Path, term_lower: &str) -> io::Result<Option<LineMatch>> {
    find_with(path, &Needle::new(term_lower), &mut Scanner::default())
}

/// [`find_in_file`] with a prepared needle and the buffers of the calling thread.
fn find_with(path: &Path, needle: &Needle, scanner: &mut Scanner) -> io::Result<Option<LineMatch>> {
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
