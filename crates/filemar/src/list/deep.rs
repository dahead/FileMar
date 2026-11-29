//! Items selected below the shown folder: the library's books on the shelves of subfolders. The list's own
//! selection is one flag per item of the shown folder, so these are kept beside it by folder and name, and the
//! selection's API (`selected_items`, `selected_paths`, the counts and totals) includes them: every command, the
//! clipboard and a drag work on both together. They stay while the tab switches to a classic view (the status bar
//! adds how many lie in subfolders, a click on it goes back to the library) and go with a plain click, Select none,
//! browsing to another folder or a drawn view other than the library. After file operations, those in a changed
//! folder are looked for on a worker and the gone ones leave.

use super::FileList;
use super::receive::Async;
use filemar_fs::listing::natural_cmp;
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// What is known of a selected item.
#[derive(Clone, Copy)]
pub(super) struct DeepItem {
    pub(crate) dir: bool,
    pub(crate) size: u64,
}

/// The items selected below the shown folder, by folder.
#[derive(Default)]
pub(super) struct DeepSelection {
    folders: Vec<(PathBuf, HashMap<OsString, DeepItem>)>,
    count: usize,
    /// Bumped whenever the selection changes (the window's bars rebuild only then).
    pub(crate) version: u64,
}

impl DeepSelection {
    pub(super) fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub(super) fn count(&self) -> usize {
        self.count
    }

    /// The selected items of `folder`.
    pub(super) fn of(&self, folder: &Path) -> Option<&HashMap<OsString, DeepItem>> {
        self.folders.iter().find(|(f, _)| f == folder).map(|(_, items)| items)
    }

    pub(super) fn contains(&self, folder: &Path, name: &OsStr) -> bool {
        self.of(folder).is_some_and(|items| items.contains_key(name))
    }

    /// Selects (`on`) or deselects `name` of `folder`.
    pub(super) fn set(&mut self, folder: &Path, name: &OsStr, item: DeepItem, on: bool) {
        let pos = self.folders.iter().position(|(f, _)| f == folder);
        let changed = match (pos, on) {
            (Some(p), true) => self.folders[p].1.insert(name.to_owned(), item).is_none(),
            (None, true) => {
                self.folders.push((folder.to_path_buf(), HashMap::from([(name.to_owned(), item)])));
                true
            }
            (Some(p), false) => {
                let gone = self.folders[p].1.remove(name).is_some();
                if self.folders[p].1.is_empty() {
                    self.folders.swap_remove(p);
                }
                gone
            }
            (None, false) => false,
        };
        if changed {
            self.count = if on { self.count + 1 } else { self.count - 1 };
            self.version = self.version.wrapping_add(1);
        }
    }

    pub(super) fn clear(&mut self) {
        if self.count > 0 {
            self.folders.clear();
            self.count = 0;
            self.version = self.version.wrapping_add(1);
        }
    }

    /// Every selected item's path and whether it is a folder: folder by folder, each in natural name order.
    pub(super) fn items(&self) -> Vec<(PathBuf, bool)> {
        let mut out = Vec::with_capacity(self.count);
        for (folder, items) in &self.folders {
            let mut names: Vec<(&OsString, &DeepItem)> = items.iter().collect();
            names.sort_by(|a, b| natural_cmp(&a.0.to_string_lossy(), &b.0.to_string_lossy()));
            out.extend(names.into_iter().map(|(name, item)| (folder.join(name), item.dir)));
        }
        out
    }

    /// Names of the selected items (whether each is a folder); names that are not Unicode are left out.
    pub(super) fn names(&self) -> impl Iterator<Item = (&str, bool)> {
        let items = self.folders.iter().flat_map(|(_, items)| items.iter());
        items.filter_map(|(name, item)| Some((name.to_str()?, item.dir)))
    }

    /// Files, folders, archives and the size of the files.
    pub(super) fn summary(&self) -> super::annotations::SelectionSummary {
        let mut s = super::annotations::SelectionSummary::default();
        for (name, item) in self.folders.iter().flat_map(|(_, items)| items.iter()) {
            if item.dir {
                s.folders += 1;
            } else {
                s.files += 1;
                s.bytes += item.size;
                if crate::archive::is_extractable(&name.to_string_lossy()) {
                    s.archives += 1;
                }
            }
        }
        s
    }

    /// Deselects the items at `paths`.
    pub(super) fn remove_paths(&mut self, paths: &[PathBuf]) {
        for p in paths {
            if let (Some(folder), Some(name)) = (p.parent(), p.file_name()) {
                self.set(folder, name, DeepItem { dir: false, size: 0 }, false);
            }
        }
    }
}

impl FileList {
    /// Number of the items selected below the shown folder.
    pub(crate) fn deep_count(&self) -> usize {
        self.core.deep().count()
    }

    /// Lets the items selected below the shown folder go.
    pub(super) fn deep_clear(&mut self) {
        self.core.deep_mut().clear();
    }

    /// What the status bar adds while items below the shown folder are selected: "and 5 selected in subfolders".
    pub(super) fn deep_status(&self) -> Option<String> {
        let n = self.core.deep().count();
        if n == 0 {
            return None;
        }
        let mut number = String::new();
        crate::format::thousands(n as u64, &mut number);
        Some(filemar_i18n::tn!("library.selected_below", n, number))
    }

    /// After file operations that changed `changed` folders: the items selected in them are looked for on a
    /// worker; the gone ones leave the selection.
    pub(crate) fn deep_recheck(&mut self, changed: &[PathBuf]) {
        let case = filemar_platform::current().path_case();
        let paths: Vec<PathBuf> = self
            .core
            .deep()
            .items()
            .into_iter()
            .map(|(p, _)| p)
            .filter(|p| p.parent().is_some_and(|f| changed.iter().any(|c| case.is_under(f, c))))
            .collect();
        if paths.is_empty() {
            return;
        }
        let send = self.sender();
        let _ = crate::worker::start("deep-recheck", move || {
            let gone: Vec<PathBuf> = paths.into_iter().filter(|p| std::fs::symlink_metadata(p).is_err()).collect();
            if !gone.is_empty() {
                send(Async::DeepGone(gone));
            }
        });
    }

    /// Items selected below the shown folder are gone.
    pub(super) fn set_deep_gone(&mut self, gone: &[PathBuf]) {
        self.core.deep_mut().remove_paths(gone);
    }
}
