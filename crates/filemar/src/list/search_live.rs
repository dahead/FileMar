//! Keeping search results current. The searched subfolders are not watched; instead the results follow what
//! filemar itself does: a rename changes the hit in place (no new search), and after every finished file operation
//! the hits are checked on a worker and the ones that are gone (deleted, moved away) leave the list. Cut items are
//! faded like in a folder.

use super::FileList;
use super::core::IndexStamp;
use super::receive::Async;
use filemar_fs::listing::ItemIx;
use std::path::{Path, PathBuf};

impl FileList {
    /// A hit of the results was renamed from `old` to `new` in `folder`: it changes in place and stays selected.
    /// Returns false when the list shows no results (the caller reloads the folder instead).
    pub(super) fn rename_in_results(&mut self, folder: &Path, old: &str, new: &str) -> bool {
        if self.search.is_none() {
            return false;
        }
        let found = self.core.listing().ixs().find(|&i| {
            !self.core.listing().item(i).is_removed()
                && self.core.listing().name(i) == old
                && self.item_folder(i) == folder
        });
        let Some(i) = found else { return true };
        let meta = self.core.listing().meta(i);
        let listing = self.listing_mut();
        listing.mark_removed(i);
        let new_i = listing.push_str(new, meta);
        if let Some(r) = &mut self.search {
            let dir = r.item_dir[i];
            r.item_dir.push(dir);
            if let Some(line) = r.matches.get(i).cloned() {
                r.matches.push(line);
            }
        }
        self.core.shown_mut().order_mut().retain(|&x| x != i);
        self.core.shown_mut().order_mut().push(new_i);
        let len = self.core.listing().len();
        self.core.sel_mut().resize(len);
        self.core.sel_mut().clear();
        self.core.sel_mut().set(new_i, true);
        self.core.sel_mut().set_cursor(Some(new_i));
        self.core.sel_mut().set_anchor(Some(new_i));
        self.resort();
        true
    }

    /// After file operations that touched `changed` folders: checks on a worker which hits in or below them still
    /// exist; the others leave the results. Only those hits' paths are made (per hit folder, not per hit, it is
    /// decided whether an operation touched it).
    pub(crate) fn recheck_results(&mut self, changed: &[PathBuf]) {
        let Some(r) = &self.search else { return };
        if r.is_running() || changed.is_empty() {
            return;
        }
        let case = filemar_platform::current().path_case();
        let touched: Vec<bool> = r
            .dirs
            .iter()
            .map(|d| {
                // The searched folder is `root`, not the shown folder (a saved search's tab shows `::Search:<name>`).
                let folder = if d.is_empty() { r.root.path().to_path_buf() } else { r.root.path().join(d) };
                changed.iter().any(|c| case.is_under(&folder, c))
            })
            .collect();
        let hits: Vec<(ItemIx, PathBuf)> = self
            .core
            .shown()
            .order()
            .iter()
            .filter(|&&i| touched.get(r.item_dir[i] as usize).copied().unwrap_or(false))
            .map(|&i| (i, self.item_path(i)))
            .collect();
        if hits.is_empty() {
            return;
        }
        let (send, stamp) = (self.sender(), self.core.content().index_stamp());
        let _ = crate::worker::start("search-recheck", move || {
            let gone: Vec<ItemIx> =
                hits.into_iter().filter(|(_, p)| p.symlink_metadata().is_err()).map(|(i, _)| i).collect();
            if !gone.is_empty() {
                send(Async::ResultsGone(stamp, gone));
            }
        });
    }

    /// Hits found gone by [`Self::recheck_results`] (ignored when the list shows something else by now).
    pub(super) fn remove_results(&mut self, stamp: IndexStamp, gone: &[ItemIx]) {
        if !self.core.content().accepts(stamp) || self.search.is_none() {
            return;
        }
        for &i in gone {
            if !self.core.listing().contains(i) {
                continue;
            }
            self.listing_mut().mark_removed(i);
            self.core.sel_mut().set(i, false);
        }
        // The removed mark answers "gone?" in constant time (a search of `gone` per hit was quadratic).
        let p = self.core.parts();
        let listing = p.content.listing();
        if p.sel.cursor().is_some_and(|c| listing.item(c).is_removed()) {
            p.sel.set_cursor(None);
        }
        p.shown.order_mut().retain(|&i| !listing.item(i).is_removed());
        self.rebuild_view();
    }

    /// The cut items among the hits: the cut folder relative to the searched one (`root`) is one of the hit folders.
    pub(super) fn cut_in_results(&mut self, cut: &crate::ops::clip::CutMark) {
        let Some(r) = &self.search else { return };
        let case = filemar_platform::current().path_case();
        let (cut_key, folder_key) = (case.path_key(&cut.folder), case.path_key(r.root.path()));
        let Ok(rel) = Path::new(&cut_key).strip_prefix(&folder_key) else { return };
        let rel = rel.to_string_lossy();
        let Some(dir) = r.dirs.iter().position(|d| case.path_key(Path::new(d)) == rel) else { return };
        for i in self.core.listing().ixs() {
            if r.item_dir[i] as usize == dir && cut.names.contains(self.core.listing().name(i)) {
                self.cut.items.insert(i);
            }
        }
    }
}
