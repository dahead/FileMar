//! Totals of the selection and of the compare marks for the status bar and the command states, counted once per
//! change (selection, shown items, marks) instead of on every question: with everything selected in a 100,000 item
//! folder each count walked the whole view.

use super::FileList;
use filemar_fs::compare::{self, CompareCounts};
use std::cell::Cell;

/// What the selection holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SelectionSummary {
    pub(crate) files: usize,
    pub(crate) folders: usize,
    /// Selected files that can be extracted.
    pub(crate) archives: usize,
    /// Total size of the selected files.
    pub(crate) bytes: u64,
}

/// The versions a total was counted for: listing, shown items, selection (and the selection below the folder) or
/// marks.
type Key = (u64, u64, u64, u64);
/// Key of the compare totals: folder load, index epoch, shown items, marks.
type CompareKey = (u64, u64, u64, u64);

/// The last totals and what they were counted for.
#[derive(Default)]
pub(super) struct Summaries {
    selection: Cell<Option<(Key, SelectionSummary)>>,
    compare: Cell<Option<(CompareKey, CompareCounts)>>,
}

impl FileList {
    /// Files, folders, archives and the size of the files in the selection.
    pub(crate) fn selection_summary(&self) -> SelectionSummary {
        let key = (
            self.core.content().load_generation(),
            self.core.shown().version(),
            self.core.sel().version(),
            self.core.deep().version,
        );
        if let Some((k, s)) = self.summaries.selection.get()
            && k == key
        {
            return s;
        }
        let mut s = self.core.deep().summary();
        for i in self.core.sel().in_order(self.core.shown().view()) {
            let it = self.core.listing().item(i);
            if it.is_dir() {
                s.folders += 1;
            } else {
                s.files += 1;
                s.bytes += it.size;
                if crate::archive::is_extractable(self.core.listing().name(i)) {
                    s.archives += 1;
                }
            }
        }
        self.summaries.selection.set(Some((key, s)));
        s
    }

    /// Totals of the compare marks over the shown items (`None` while not comparing).
    pub(super) fn compare_counts(&self) -> Option<CompareCounts> {
        let marks = self.annotations.compare().valid(self.core.content().index_stamp())?;
        if let Some(c) = self.annotations.compare().filtered() {
            return Some(c);
        }
        let key = (
            self.core.content().index_stamp().load,
            self.core.content().index_stamp().epoch,
            self.core.shown().version(),
            self.annotations.compare().version(),
        );
        if let Some((k, c)) = self.summaries.compare.get()
            && k == key
        {
            return Some(c);
        }
        let c = compare::counts(marks, self.core.shown().view());
        self.summaries.compare.set(Some((key, c)));
        Some(c)
    }
}
