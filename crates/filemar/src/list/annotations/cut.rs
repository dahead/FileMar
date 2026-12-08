//! The cut items of the shown folder (shown faded): followed from the clipboard's cut mark, rebuilt only when the cut
//! set, the folder load, the index epoch or the item count changed ([`super::Annotations::sync`]); among search
//! hits the cut folder is one of the hits' folders.

use super::sync::SyncInputs;
use crate::ops::clip::CutVersion;
use filemar_fs::listing::ItemIx;
use filemar_view::core::IndexStamp;
use std::collections::HashSet;

/// What a set of cut items is built for.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct CutKey {
    /// The clipboard's cut mark.
    cut: CutVersion,
    /// What an item index means.
    stamp: IndexStamp,
    /// How many items the folder has.
    items: usize,
}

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
}

impl CutMarks {
    /// Follows the clipboard's cut items (only work when the cut set, the folder or the items changed); among
    /// search hits the cut folder is one of the hits' folders.
    pub(super) fn sync(&mut self, inputs: &SyncInputs<'_>) {
        let (core, cut) = (inputs.core, inputs.cut);
        let stamp = core.content().index_stamp();
        let version = cut.map_or_else(CutVersion::default, |c| c.version);
        if !self.start(CutKey { cut: version, stamp, items: core.listing().len() }) {
            return;
        }
        let Some(cut) = cut.and_then(|c| c.items.as_ref()).filter(|c| !c.names.is_empty()) else { return };
        let listing = core.listing();
        if let Some(results) = inputs.results {
            let Some(dir) = results.cut_dir(cut) else { return };
            self.items
                .extend(listing.ixs().filter(|&i| results.dir_of(i) == dir && cut.names.contains(listing.name(i))));
            return;
        }
        let case = filemar_platform::current().path_case();
        if case.path_key(&cut.folder) != case.path_key(core.folder()) {
            return;
        }
        self.items.extend(listing.ixs().filter(|&i| cut.names.contains(listing.name(i))));
    }
}
