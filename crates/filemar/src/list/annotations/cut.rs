//! The cut items of the shown folder (shown faded): followed from the clipboard's cut mark, rebuilt only when the cut
//! set, the folder load, the index epoch or the item count changed; among search hits the cut folder is one of the
//! hits' folders.

use crate::list::FileList;
use crate::ops::clip::CutMark;
use filemar_fs::listing::ItemIx;
use gpui::Context;
use std::collections::HashSet;

/// (cut version, load generation, index epoch, item count) a set of cut items is built for.
type CutKey = (u64, u64, u64, usize);

/// The cut items of the shown folder, by item index.
#[derive(Default)]
pub(in crate::list) struct CutMarks {
    key: CutKey,
    items: HashSet<ItemIx>,
}

impl CutMarks {
    pub(in crate::list) fn is_cut(&self, item: ItemIx) -> bool {
        !self.items.is_empty() && self.items.contains(&item)
    }

    /// The set is wanted for `key`: another key empties it and answers yes (fill it again).
    fn start(&mut self, key: CutKey) -> bool {
        if self.key == key {
            return false;
        }
        self.key = key;
        self.items.clear();
        true
    }

    fn insert(&mut self, item: ItemIx) {
        self.items.insert(item);
    }
}

impl FileList {
    /// Follows the cut items of the clipboard (only work when the cut set, the folder or the items changed).
    pub(in crate::list) fn sync_cut(&mut self, cx: &Context<Self>) {
        let cut = cx.try_global::<CutMark>();
        let version = cut.map_or(0, |c| c.version);
        let stamp = self.core.content().index_stamp();
        if !self.annotations.cut_mut().start((version, stamp.load, stamp.epoch, self.core.listing().len())) {
            return;
        }
        let Some(cut) = cut else { return };
        if cut.names.is_empty() {
            return;
        }
        if self.finding.in_search() {
            self.cut_in_results(cut);
            return;
        }
        let case = filemar_platform::current().path_case();
        if case.path_key(&cut.folder) != case.path_key(self.core.folder()) {
            return;
        }
        for i in self.core.listing().ixs() {
            if cut.names.contains(self.core.listing().name(i)) {
                self.annotations.cut_mut().insert(i);
            }
        }
    }

    /// The cut items among the hits: the cut folder relative to the searched one (`root`) is one of the hit folders.
    fn cut_in_results(&mut self, cut: &CutMark) {
        let Some(r) = self.finding.results() else { return };
        let Some(dir) = r.cut_dir(cut) else { return };
        for i in self.core.listing().ixs() {
            if r.in_dir(i, dir) && cut.names.contains(self.core.listing().name(i)) {
                self.annotations.cut_mut().insert(i);
            }
        }
    }
}
