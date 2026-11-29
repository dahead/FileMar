//! The last totals of the selection and of the compare marks, each with the versions it was counted for, so a total
//! is counted once per change (selection, shown items, marks) instead of on every question.

use super::summary::SelectionSummary;
use filemar_fs::compare::CompareCounts;
use std::cell::Cell;

/// The versions a total was counted for: listing, shown items, selection (and the selection below the folder) or
/// marks.
pub(super) type SummaryKey = (u64, u64, u64, u64);

/// The last totals and what they were counted for.
#[derive(Default)]
pub(in crate::list) struct Summaries {
    selection: Cell<Option<(SummaryKey, SelectionSummary)>>,
    /// Key: folder load, index epoch, shown items, marks.
    compare: Cell<Option<(SummaryKey, CompareCounts)>>,
}

impl Summaries {
    /// The selection's totals for `key`: the kept ones, or `count`'s, kept from now on.
    pub(super) fn selection(&self, key: SummaryKey, count: impl FnOnce() -> SelectionSummary) -> SelectionSummary {
        cached(&self.selection, key, count)
    }

    /// The compare marks' totals for `key`: the kept ones, or `count`'s, kept from now on.
    pub(super) fn compare(&self, key: SummaryKey, count: impl FnOnce() -> CompareCounts) -> CompareCounts {
        cached(&self.compare, key, count)
    }
}

fn cached<T: Copy>(cell: &Cell<Option<(SummaryKey, T)>>, key: SummaryKey, count: impl FnOnce() -> T) -> T {
    if let Some((k, v)) = cell.get()
        && k == key
    {
        return v;
    }
    let v = count();
    cell.set(Some((key, v)));
    v
}
