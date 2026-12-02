//! The last totals of the selection and of the compare marks, each with the versions it was counted for, so a total
//! is counted once per change (selection, shown items, marks) instead of on every question.

use super::summary::SelectionSummary;
use filemar_fs::compare::CompareCounts;
use filemar_view::built::Built;
use std::cell::Cell;

/// The versions a total was counted for: listing, shown items, selection (and the selection below the folder) or
/// marks.
pub(super) type SummaryKey = (u64, u64, u64, u64);

/// The last totals and what they were counted for; counted on a read (`&self`), hence the `Cell`s.
#[derive(Default)]
pub(in crate::list) struct Summaries {
    selection: Cell<Built<SummaryKey, SelectionSummary>>,
    /// Key: folder load, index epoch, shown items, marks.
    compare: Cell<Built<SummaryKey, CompareCounts>>,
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

fn cached<T: Copy>(cell: &Cell<Built<SummaryKey, T>>, key: SummaryKey, count: impl FnOnce() -> T) -> T {
    let mut built = cell.get();
    if let Some(&v) = built.get(key) {
        return v;
    }
    let v = count();
    built.set(key, v);
    cell.set(built);
    v
}
