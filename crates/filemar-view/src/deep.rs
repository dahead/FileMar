//! Items selected below the shown folder: the library's books on the shelves of subfolders. The list's own
//! selection is one flag per item of the shown folder, so these are kept beside it by folder and name, and the
//! selection's API (`targets`, `selected_items`, the counts and totals) includes them: every command, the
//! clipboard and a drag work on both together. They stay while the tab switches to a classic view (the status bar
//! adds how many lie in subfolders, a click on it goes back to the library) and go with a plain click, Select none,
//! browsing to another folder or a drawn view other than the library. After file operations, those in a changed
//! folder are looked for on a worker and the gone ones leave.

use filemar_fs::listing::{FileType, ItemKind, natural_cmp};
use filemar_fs::path::Item;
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// What is known of a selected item.
#[derive(Clone, Copy)]
pub struct DeepItem {
    pub kind: ItemKind,
    pub size: u64,
}

/// The items selected below the shown folder, by folder.
#[derive(Default)]
pub struct DeepSelection {
    folders: Vec<(PathBuf, HashMap<OsString, DeepItem>)>,
    count: usize,
    /// Bumped whenever the selection changes (the window's bars rebuild only then).
    pub version: u64,
}

impl DeepSelection {
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn count(&self) -> usize {
        self.count
    }

    /// The selected items of `folder`.
    pub fn of(&self, folder: &Path) -> Option<&HashMap<OsString, DeepItem>> {
        self.folders.iter().find(|(f, _)| f == folder).map(|(_, items)| items)
    }

    pub fn contains(&self, folder: &Path, name: &OsStr) -> bool {
        self.of(folder).is_some_and(|items| items.contains_key(name))
    }

    /// Selects `name` of `folder`.
    pub fn select(&mut self, folder: &Path, name: &OsStr, item: DeepItem) {
        let added = match self.folders.iter().position(|(f, _)| f == folder) {
            Some(p) => self.folders[p].1.insert(name.to_owned(), item).is_none(),
            None => {
                self.folders.push((folder.to_path_buf(), HashMap::from([(name.to_owned(), item)])));
                true
            }
        };
        if added {
            self.count += 1;
            self.version = self.version.wrapping_add(1);
        }
    }

    /// Deselects `name` of `folder`.
    pub fn deselect(&mut self, folder: &Path, name: &OsStr) {
        let Some(p) = self.folders.iter().position(|(f, _)| f == folder) else { return };
        let gone = self.folders[p].1.remove(name).is_some();
        if self.folders[p].1.is_empty() {
            self.folders.swap_remove(p);
        }
        if gone {
            self.count -= 1;
            self.version = self.version.wrapping_add(1);
        }
    }

    pub fn clear(&mut self) {
        if self.count > 0 {
            self.folders.clear();
            self.count = 0;
            self.version = self.version.wrapping_add(1);
        }
    }

    /// Every selected item: folder by folder, each in natural name order.
    pub fn items(&self) -> Vec<Item> {
        let mut out = Vec::with_capacity(self.count);
        for (folder, items) in &self.folders {
            let mut names: Vec<(&OsString, &DeepItem)> = items.iter().collect();
            names.sort_by(|a, b| natural_cmp(&a.0.to_string_lossy(), &b.0.to_string_lossy()));
            out.extend(names.into_iter().map(|(name, item)| Item::new(folder.join(name), item.kind)));
        }
        out
    }

    /// The types of the selected items, read from their names.
    pub fn types(&self) -> impl Iterator<Item = FileType> {
        let items = self.folders.iter().flat_map(|(_, items)| items.iter());
        items.map(|(name, item)| FileType::of_name(item.kind, &name.to_string_lossy()))
    }

    /// The selected items with what is known of them.
    pub fn entries(&self) -> impl Iterator<Item = (&OsStr, &DeepItem)> {
        self.folders.iter().flat_map(|(_, items)| items.iter()).map(|(name, item)| (name.as_os_str(), item))
    }

    /// Deselects the items at `paths`.
    pub fn remove_paths(&mut self, paths: &[PathBuf]) {
        for p in paths {
            if let (Some(folder), Some(name)) = (p.parent(), p.file_name()) {
                self.deselect(folder, name);
            }
        }
    }
}
