//! An item's value in the order of one column ([`SortValue`]): what a column gives for each item so the list can
//! sort by it. Numbers sort as they are, texts in natural order; items without a value come last in ascending order
//! and first in descending order.

use std::borrow::Cow;

/// The place of an item in the order of one column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SortValue<'a> {
    /// Sizes, times (`Timestamp::order_key`), ranks, durations, pixel counts.
    Number(u64),
    /// A text, sorted in natural order (search folders, matches, checksums, original locations); owned when the
    /// column puts it together.
    Text(Cow<'a, str>),
    /// The item has no value in this column (no media facts, no date of deletion).
    Missing,
}
