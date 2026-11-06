//! Keeping search results current. The searched subfolders are not watched; instead the results follow what
//! filemar itself does: a rename changes the hit in place (no new search), and after every finished file operation
//! the hits are checked on a worker and the ones that are gone (deleted, moved away) leave the list. Cut items are
//! faded like in a folder.

use super::{Async, FileList};
use filemar_core::listing::ItemMeta;
use std::path::{Path, PathBuf};

impl FileList {
    /// A hit of the results was renamed from `old` to `new` in `folder`: it changes in place and stays selected.
    /// Returns false when the list shows no results (the caller reloads the folder instead).
    pub(super) fn rename_in_results(&mut self, folder: &Path, old: &str, new: &str) -> bool {
        if self.search.is_none() {
            return false;
        }
        let found = (0..self.listing.len()).find(|&i| {
            !self.listing.item(i).is_removed() && self.listing.name(i) == old && self.item_folder(i) == folder
        });
        let Some(i) = found else { return true };
        let item = *self.listing.item(i);
        let meta = ItemMeta { attrs: item.attrs, size: item.size, modified: item.modified, created: item.created };
        self.listing.mark_removed(i);
        self.listing.push_str(new, meta);
        let new_i = (self.listing.len() - 1) as u32;
        if let Some(r) = &mut self.search {
            let dir = r.item_dir[i];
            r.item_dir.push(dir);
            if r.matches.len() > i {
                let line = r.matches[i].clone();
                r.matches.push(line);
            }
        }
        self.order.retain(|&x| x as usize != i);
        self.order.push(new_i);
        self.sel.resize(self.listing.len());
        self.sel.clear();
        self.sel.set(new_i, true);
        self.sel.cursor = Some(new_i);
        self.sel.anchor = Some(new_i);
        self.resort();
        true
    }

    /// After file operations: checks on a worker which hits still exist; the others leave the results.
    pub fn recheck_results(&mut self) {
        let Some(r) = &self.search else { return };
        if r.is_running() {
            return;
        }
        let hits: Vec<(u32, PathBuf)> = self.order.iter().map(|&i| (i, self.item_path(i as usize))).collect();
        let (tx, ctx, generation) = (self.async_tx.clone(), self.ctx.clone(), self.load_generation);
        let _ = std::thread::Builder::new().name("search-recheck".into()).spawn(move || {
            let gone: Vec<u32> =
                hits.into_iter().filter(|(_, p)| p.symlink_metadata().is_err()).map(|(i, _)| i).collect();
            if !gone.is_empty() && tx.send(Async::ResultsGone(generation, gone)).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    /// Hits found gone by [`Self::recheck_results`] (ignored when the list shows something else by now).
    pub(super) fn remove_results(&mut self, generation: u64, gone: &[u32]) {
        if generation != self.load_generation || self.search.is_none() {
            return;
        }
        for &i in gone {
            self.listing.mark_removed(i as usize);
            self.sel.set(i, false);
        }
        if self.sel.cursor.is_some_and(|c| gone.contains(&c)) {
            self.sel.cursor = None;
        }
        self.order.retain(|i| !gone.contains(i));
        self.rebuild_view();
    }

    /// The cut items among the hits: the cut folder relative to the searched one is one of the hit folders.
    pub(super) fn cut_in_results(&mut self, cut: &super::CutMark) {
        let Some(r) = &self.search else { return };
        let case = self.platform.path_case();
        let (cut_key, folder_key) = (case.path_key(&cut.folder), case.path_key(&self.folder));
        let Ok(rel) = Path::new(&cut_key).strip_prefix(&folder_key) else { return };
        let rel = rel.to_string_lossy();
        let Some(dir) = r.dirs.iter().position(|d| case.path_key(Path::new(d)) == rel) else { return };
        for i in 0..self.listing.len() {
            if r.item_dir[i] as usize == dir && cut.names.contains(self.listing.name(i)) {
                self.cut.items.insert(i as u32);
            }
        }
    }
}
