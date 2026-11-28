//! Walking a folder tree for a search: every item below a folder, with the options that decide what is visited.

use crate::control::Control;
use crate::dir_reader::DirReader;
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
