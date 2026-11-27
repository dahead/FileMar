//! Keeping search results current. The searched subfolders are not watched; instead the results follow what
//! filemar itself does: a rename changes the hit in place (no new search), and after every finished file operation
//! the hits are checked on a worker and the ones that are gone (deleted, moved away) leave the list. Cut items are
//! faded like in a folder.

use super::FileList;
use super::receive::Async;
use filemar_core::listing::ItemIx;
use std::path::{Path, PathBuf};

impl FileList {
    /// A hit of the results was renamed from `old` to `new` in `folder`: it changes in place and stays selected.
    /// Returns false when the list shows no results (the caller reloads the folder instead).
    pub(super) fn rename_in_results(&mut self, folder: &Path, old: &str, new: &str) -> bool {
        if self.search.is_none() {
            return false;
        }
        let found = self.core.listing.ixs().find(|&i| {
            !self.core.listing.item(i).is_removed() && self.core.listing.name(i) == old && self.item_folder(i) == folder
        });
        let Some(i) = found else { return true };
        let meta = self.core.listing.meta(i);
        let listing = self.listing_mut();
        listing.mark_removed(i);
        listing.push_str(new, meta);
        let new_i = ItemIx::from_usize(self.core.listing.len() - 1);
        if let Some(r) = &mut self.search {
            let dir = r.item_dir[i.as_usize()];
            r.item_dir.push(dir);
            if r.matches.len() > i.as_usize() {
                let line = r.matches[i.as_usize()].clone();
                r.matches.push(line);
            }
        }
        self.order.retain(|&x| x != i);
        self.order.push(new_i);
        self.core.sel.resize(self.core.listing.len());
        self.core.sel.clear();
        self.core.sel.set(new_i, true);
        self.core.sel.cursor = Some(new_i);
        self.core.sel.anchor = Some(new_i);
        self.resort();
        true
    }

    /// After file operations that touched `changed` folders: checks on a worker which hits in or below them still
    /// exist; the others leave the results. Only those hits' paths are made (per hit folder, not per hit, it is
    /// decided whether an operation touched it).
    pub fn recheck_results(&mut self, changed: &[PathBuf]) {
        let Some(r) = &self.search else { return };
        if r.is_running() || changed.is_empty() {
            return;
        }
        let case = self.core.platform.path_case();
        let touched: Vec<bool> = r
            .dirs
            .iter()
            .map(|d| {
                // The searched folder is `root`, not the shown folder (a saved search's tab shows `::Search:<name>`).
                let folder = if d.is_empty() { r.root.clone() } else { r.root.join(d) };
                changed.iter().any(|c| case.is_under(&folder, c))
            })
            .collect();
        let hits: Vec<(ItemIx, PathBuf)> = self
            .order
            .iter()
            .filter(|&&i| touched.get(r.item_dir[i.as_usize()] as usize).copied().unwrap_or(false))
            .map(|&i| (i, self.item_path(i)))
            .collect();
        if hits.is_empty() {
            return;
        }
        let (send, generation) = (self.sender(), self.core.load_generation);
        let _ = std::thread::Builder::new().name("search-recheck".into()).spawn(move || {
            let gone: Vec<ItemIx> =
                hits.into_iter().filter(|(_, p)| p.symlink_metadata().is_err()).map(|(i, _)| i).collect();
            if !gone.is_empty() {
                send(Async::ResultsGone(generation, gone));
            }
        });
    }

    /// Hits found gone by [`Self::recheck_results`] (ignored when the list shows something else by now).
    pub(super) fn remove_results(&mut self, generation: u64, gone: &[ItemIx]) {
        if generation != self.core.load_generation || self.search.is_none() {
            return;
        }
        for &i in gone {
            self.listing_mut().mark_removed(i);
            self.core.sel.set(i, false);
        }
        // The removed mark answers "gone?" in constant time (a search of `gone` per hit was quadratic).
        let listing = &self.core.listing;
        if self.core.sel.cursor.is_some_and(|c| listing.item(c).is_removed()) {
            self.core.sel.cursor = None;
        }
        self.order.retain(|&i| !listing.item(i).is_removed());
        self.rebuild_view();
    }

    /// The cut items among the hits: the cut folder relative to the searched one (`root`) is one of the hit folders.
    pub(super) fn cut_in_results(&mut self, cut: &super::CutMark) {
        let Some(r) = &self.search else { return };
        let case = self.core.platform.path_case();
        let (cut_key, folder_key) = (case.path_key(&cut.folder), case.path_key(&r.root));
        let Ok(rel) = Path::new(&cut_key).strip_prefix(&folder_key) else { return };
        let rel = rel.to_string_lossy();
        let Some(dir) = r.dirs.iter().position(|d| case.path_key(Path::new(d)) == rel) else { return };
        for i in self.core.listing.ixs() {
            if r.item_dir[i.as_usize()] as usize == dir && cut.names.contains(self.core.listing.name(i)) {
                self.cut.items.insert(i);
            }
        }
    }
}
