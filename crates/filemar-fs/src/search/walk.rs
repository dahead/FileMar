//! Walking a folder tree for a search: every item below a folder, with the options that decide what is visited.

use crate::control::Control;
use crate::listing::DirReader;
use crate::listing::{Attr, ItemMeta};
use crate::path::LocalPath;
use std::ffi::OsStr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchOptions {
    /// Include subfolders.
    pub recursive: bool,
    pub include_hidden: bool,
    pub max_results: usize,
}

/// The folders a search could not read (denied, gone while walking): they are left out of its results.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Unreadable {
    pub folders: u64,
}

/// What a search found: its hits (at most [`SearchOptions::max_results`]) and the folders it could not read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Searched {
    pub hits: usize,
    pub unreadable: Unreadable,
}

impl Default for SearchOptions {
    fn default() -> Self {
        Self { recursive: true, include_hidden: false, max_results: 50_000 }
    }
}

/// Visits every entry below `root` (not `root` itself), folders before their contents. `visit` gets the
/// folder, the name and the metadata, and returns `false` to stop. Unreadable folders are skipped; returns how
/// many there were (`root` included).
pub fn walk(
    root: &LocalPath,
    reader: &dyn DirReader,
    options: &SearchOptions,
    control: &Control,
    visit: &mut dyn FnMut(&LocalPath, &OsStr, &ItemMeta) -> bool,
) -> Unreadable {
    let mut unreadable = Unreadable::default();
    let mut stack: Vec<LocalPath> = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        if control.checkpoint().is_err() {
            return unreadable;
        }
        let mut subdirs = Vec::new();
        let mut stop = false;
        let read = reader.read_dir(&dir, &mut |name, meta| {
            if stop || (!options.include_hidden && meta.attrs.has(Attr::Hidden)) {
                return;
            }
            if !visit(&dir, name, &meta) {
                stop = true;
                return;
            }
            if options.recursive && meta.kind.is_folder() {
                let path = dir.join(name);
                if !meta.attrs.has(Attr::Reparse) || reader.enter_link(&path) {
                    subdirs.push(path);
                }
            }
        });
        if read.is_err() {
            unreadable.folders += 1;
        }
        if stop {
            return unreadable;
        }
        // Reverse so the stack visits subfolders in directory order.
        stack.extend(subdirs.into_iter().rev());
    }
    unreadable
}
