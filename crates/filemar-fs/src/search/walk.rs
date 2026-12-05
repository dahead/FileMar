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

impl Default for SearchOptions {
    fn default() -> Self {
        Self { recursive: true, include_hidden: false, max_results: 50_000 }
    }
}

/// Visits every entry below `root` (not `root` itself), folders before their contents. `visit` gets the
/// folder, the name and the metadata, and returns `false` to stop. Unreadable folders are skipped.
pub fn walk(
    root: &LocalPath,
    reader: &dyn DirReader,
    options: &SearchOptions,
    control: &Control,
    visit: &mut dyn FnMut(&LocalPath, &OsStr, &ItemMeta) -> bool,
) {
    let mut stack: Vec<LocalPath> = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        if control.checkpoint().is_err() {
            return;
        }
        let mut subdirs = Vec::new();
        let mut stop = false;
        let _ = reader.read_dir(&dir, &mut |name, meta| {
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
        if stop {
            return;
        }
        // Reverse so the stack visits subfolders in directory order.
        stack.extend(subdirs.into_iter().rev());
    }
}
