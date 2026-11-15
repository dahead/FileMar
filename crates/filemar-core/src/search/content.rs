//! Full-text search: finds files containing a text (case-insensitive substring, no wildcards) and reports
//! the first matching line. Skipped: cloud-only files, empty files, files over 50 MB, binary files
//! (NUL in the first 4 KB, unless UTF-16) and known binary formats by extension.

use super::{SearchOptions, walk};
use crate::control::Control;
use crate::dir_reader::DirReader;
use crate::listing::{ATTR_DIRECTORY, ATTR_OFFLINE, ATTR_RECALL_ON_DATA_ACCESS, ItemMeta};
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};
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
    let term = term.trim().to_lowercase();
    if term.is_empty() {
        return 0;
    }
    let workers = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(2, 8));
    let hits = AtomicUsize::new(0);
    let (tx, rx) = mpsc::sync_channel::<(PathBuf, ItemMeta)>(1024);
    let rx = Mutex::new(rx);
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                loop {
                    let Ok((path, meta)) = rx.lock().unwrap_or_else(|e| e.into_inner()).recv() else { return };
                    if control.is_cancelled() || hits.load(Ordering::Relaxed) >= options.max_results {
                        continue; // drain the queue so the walker can finish
                    }
                    if let Ok(Some((line, snippet))) = find_in_file(&path, &term)
                        && hits.fetch_add(1, Ordering::Relaxed) < options.max_results
                    {
                        on_hit(ContentHit { path, meta, line, snippet });
                    }
                }
            });
        }
        walk(root, reader, options, control, &mut |dir, name, meta| {
            let candidate = meta.attrs & (ATTR_DIRECTORY | ATTR_OFFLINE | ATTR_RECALL_ON_DATA_ACCESS) == 0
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
            let ext = name[p + 1..].to_ascii_lowercase();
            SKIPPED_EXTENSIONS.contains(&ext.as_str())
        }
        _ => false,
    }
}

/// First line of `path` containing `term_lower` (lowercase), as (1-based line number, snippet).
/// `Ok(None)` for binary files and files without a match.
pub fn find_in_file(path: &Path, term_lower: &str) -> io::Result<Option<(usize, String)>> {
    let mut file = BufReader::with_capacity(64 * 1024, File::open(path)?);
    let head = file.fill_buf()?;
    if head.starts_with(&[0xFF, 0xFE]) || head.starts_with(&[0xFE, 0xFF]) {
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        return Ok(find_in_text(&decode_utf16(&bytes), term_lower));
    }
    if memchr::memchr(0, &head[..head.len().min(BINARY_PROBE)]).is_some() {
        return Ok(None);
    }
    if head.starts_with(&[0xEF, 0xBB, 0xBF]) {
        file.consume(3);
    }
    let ascii_term = term_lower.is_ascii();
    let finder = memchr::memmem::Finder::new(term_lower.as_bytes());
    let mut line = Vec::with_capacity(256);
    let mut lower = Vec::with_capacity(256);
    let mut lower_text = String::with_capacity(256);
    // Non-ASCII terms compare character by character; a final sigma counts as a sigma on both sides (the
    // lowercasing of whole strings turns a word's last Σ into ς, character by character it stays σ).
    let fold = |c: char| char::to_lowercase(c).map(|c| if c == 'ς' { 'σ' } else { c });
    let term_folded: String = if ascii_term { String::new() } else { term_lower.chars().flat_map(fold).collect() };
    let mut number = 0;
    loop {
        line.clear();
        if file.read_until(b'\n', &mut line)? == 0 {
            return Ok(None);
        }
        number += 1;
        let found = if ascii_term {
            lower.clear();
            lower.extend(line.iter().map(u8::to_ascii_lowercase));
            finder.find(&lower).is_some()
        } else {
            // Lowercased into a buffer kept across lines: no allocation per line.
            lower_text.clear();
            lower_text.extend(String::from_utf8_lossy(&line).chars().flat_map(fold));
            lower_text.contains(&term_folded)
        };
        if found {
            let text = String::from_utf8_lossy(&line);
            return Ok(Some((number, snippet(text.trim(), term_lower))));
        }
    }
}

fn find_in_text(text: &str, term_lower: &str) -> Option<(usize, String)> {
    text.lines()
        .enumerate()
        .find(|(_, l)| l.to_lowercase().contains(term_lower))
        .map(|(i, l)| (i + 1, snippet(l.trim(), term_lower)))
}

fn decode_utf16(bytes: &[u8]) -> String {
    let big_endian = bytes.starts_with(&[0xFE, 0xFF]);
    let units = bytes[2..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| if big_endian { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) });
    char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect()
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
