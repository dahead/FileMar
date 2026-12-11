//! Which column of the strip is meant, and what a column is for.

use std::ffi::OsString;

/// A column by its position in the strip, from the left.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ColumnId(usize);

impl ColumnId {
    pub(crate) fn new(position: usize) -> ColumnId {
        ColumnId(position)
    }

    pub(crate) fn position(self) -> usize {
        self.0
    }
}

/// What a column the view reads itself is for: it decides which row is marked and what a click does. The shown
/// folder's column has no role: it is the list's own rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ColumnRole {
    /// A folder on the way to the shown folder; the way leads through its item `child`.
    Ancestor { child: OsString },
    /// The folder under the cursor of the shown folder's column: a look ahead, the tab stays where it is.
    Peek,
}
