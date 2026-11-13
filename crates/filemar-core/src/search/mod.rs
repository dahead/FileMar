//! Searching below a folder: by name (same rules as the filter box) and by content (full-text).
//!
//! Rules: hidden items only if shown; linked folders are not entered unless the [`DirReader`] allows it
//! (cloud roots); results stop at [`SearchOptions::max_results`]; cancellable at any time.

mod content;
mod scan;

pub use content::{ContentHit, content_search, find_in_file};

use crate::control::Control;
use crate::dir_reader::DirReader;
use crate::listing::filter::TextFilter;
use crate::listing::{ATTR_DIRECTORY, ATTR_HIDDEN, ATTR_REPARSE, ItemMeta};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchOptions {
    /// Include subfolders.
    pub recursive: bool,
    pub include_hidden: bool,
    pub max_results: usize,
}

impl Default for SearchOptions {
    fn default() -> Self {
        Self { recursive: true, include_hidden: false, max_results: 50_000 }
    }
}

/// Visits every entry below `root` (not `root` itself), folders before their contents. `visit` gets the
/// folder, the name and the metadata, and returns `false` to stop. Unreadable folders are skipped.
pub fn walk(
    root: &Path,
    reader: &dyn DirReader,
    options: &SearchOptions,
    control: &Control,
    visit: &mut dyn FnMut(&Path, &OsStr, &ItemMeta) -> bool,
) {
    let mut stack: Vec<PathBuf> = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if control.checkpoint().is_err() {
            return;
        }
        let mut subdirs = Vec::new();
        let mut stop = false;
        let _ = reader.read_dir(&dir, &mut |name, meta| {
            if stop || (!options.include_hidden && meta.attrs & ATTR_HIDDEN != 0) {
                return;
            }
            if !visit(&dir, name, &meta) {
                stop = true;
                return;
            }
            if options.recursive && meta.attrs & ATTR_DIRECTORY != 0 {
                let path = dir.join(name);
                if meta.attrs & ATTR_REPARSE == 0 || reader.enter_link(&path) {
                    subdirs.push(path);
                }
            }
        });
        if stop {
            return;
        }
        // Reverse so the stack visits subfolders in directory order.
        stack.extend(subdirs.into_iter().rev());
    }
}

/// An item found by name: its folder and its name, borrowed from the walk (no path is built per hit).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NameHit<'a> {
    pub dir: &'a Path,
    pub name: &'a OsStr,
    pub meta: ItemMeta,
}

/// Finds items whose name matches `filter` (substring or wildcard, case-insensitive). Hits are passed to
/// `on_hit` as they are found; returns the number of hits.
pub fn name_search(
    root: &Path,
    filter: &TextFilter,
    reader: &dyn DirReader,
    options: &SearchOptions,
    control: &Control,
    on_hit: &mut dyn FnMut(NameHit<'_>),
) -> usize {
    let mut hits = 0;
    let mut lower = String::new();
    walk(root, reader, options, control, &mut |dir, name, meta| {
        lower.clear();
        lower.extend(name.to_string_lossy().chars().flat_map(char::to_lowercase));
        if filter.matches(&lower) {
            hits += 1;
            on_hit(NameHit { dir, name, meta: *meta });
        }
        hits < options.max_results
    });
    hits
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
