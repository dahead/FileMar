//! Totals of the selection for the status bar and the command states, counted once per change (selection, shown
//! items) instead of on every question: with everything selected in a 100,000 item folder each count walked the
//! whole view.

use super::FileList;
use std::cell::Cell;

/// What the selection holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SelectionSummary {
    pub files: usize,
    pub folders: usize,
    /// Selected files that can be extracted.
    pub archives: usize,
    /// Total size of the selected files.
    pub bytes: u64,
}

/// The versions a total was counted for: listing, shown items, selection.
type Key = (u64, u64, u64);

/// The last totals and what they were counted for.
#[derive(Default)]
pub(super) struct Summaries {
    selection: Cell<Option<(Key, SelectionSummary)>>,
}

impl FileList {
    /// Files, folders, archives and the size of the files in the selection.
    pub fn selection_summary(&self) -> SelectionSummary {
        let key = (self.load_generation, self.view_version, self.sel.version);
        if let Some((k, s)) = self.summaries.selection.get()
            && k == key
        {
            return s;
        }
        let mut s = SelectionSummary::default();
        for i in self.sel.in_order(&self.view) {
            let it = self.listing.item(i as usize);
            if it.is_dir() {
                s.folders += 1;
            } else {
                s.files += 1;
                s.bytes += it.size;
                if crate::archive::is_extractable(self.listing.name(i as usize)) {
                    s.archives += 1;
                }
            }
        }
        self.summaries.selection.set(Some((key, s)));
        s
    }
}
