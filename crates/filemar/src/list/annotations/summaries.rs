//! The last totals of the selection and of the compare marks, each with the versions it was counted for, so a total
//! is counted once per change (selection, shown items, marks) instead of on every question.

use super::summary::SelectionSummary;
use filemar_fs::compare::CompareCounts;
use filemar_view::built::Built;
use filemar_view::core::IndexStamp;
use std::cell::Cell;

/// What the selection's totals were counted for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct SelectionKey {
    /// The folder load.
    pub(super) load: u64,
    /// The shown items' version.
    pub(super) shown: u64,
    /// The selection's version.
    pub(super) selection: u64,
    /// The version of the selection below the folder.
    pub(super) deep: u64,
}

/// What the compare marks' totals were counted for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct CompareTotalsKey {
    /// What an item index means.
    pub(super) stamp: IndexStamp,
    /// The shown items' version.
    pub(super) shown: u64,
    /// The marks' version.
    pub(super) marks: u64,
}

/// The last totals and what they were counted for; counted on a read (`&self`), hence the `Cell`s.
#[derive(Default)]
pub(in crate::list) struct Summaries {
    selection: Cell<Built<SelectionKey, SelectionSummary>>,
    compare: Cell<Built<CompareTotalsKey, CompareCounts>>,
}

impl Summaries {
    /// The selection's totals for `key`: the kept ones, or `count`'s, kept from now on.
    pub(super) fn selection(&self, key: SelectionKey, count: impl FnOnce() -> SelectionSummary) -> SelectionSummary {
        cached(&self.selection, key, count)
    }

    /// The compare marks' totals for `key`: the kept ones, or `count`'s, kept from now on.
    pub(super) fn compare(&self, key: CompareTotalsKey, count: impl FnOnce() -> CompareCounts) -> CompareCounts {
        cached(&self.compare, key, count)
    }
}

fn cached<K: Copy + PartialEq, T: Copy>(cell: &Cell<Built<K, T>>, key: K, count: impl FnOnce() -> T) -> T {
    let mut built = cell.get();
    if let Some(&v) = built.get(key) {
        return v;
    }
    let v = count();
    built.set(key, v);
    cell.set(built);
    v
}
