//! Where things are in the terminal: a cell of the screen ([`CellPos`]), a cell of a numbered line of the screen or
//! its scrollback ([`LinePos`], [`LineNo`]), ranges of rows and columns, and the cursor as the UI reads it.

use super::modes::CursorShape;

/// The number of a line, counted from the start of the session: it stays the same while output scrolls the line
/// through the screen into the scrollback. Screen rows and scroll offsets are plain counts; this is the other row
/// space.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LineNo(u64);

impl LineNo {
    /// The line `lines` below this one.
    pub fn plus(self, lines: usize) -> LineNo {
        LineNo(self.0 + lines as u64)
    }

    /// How many lines this one is below `first`; `None` when it is above it.
    pub(crate) fn below(self, first: LineNo) -> Option<usize> {
        usize::try_from(self.0.checked_sub(first.0)?).ok()
    }

    /// This line and the ones after it up to `last`, both included.
    pub fn through(self, last: LineNo) -> impl Iterator<Item = LineNo> {
        (self.0..=last.0).map(LineNo)
    }
}

/// A cell of the screen: visible row and column, both counted from 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct CellPos {
    pub row: usize,
    pub col: usize,
}

impl CellPos {
    /// The cell in the same column of `row`.
    pub(crate) fn with_row(self, row: usize) -> CellPos {
        CellPos { row, ..self }
    }

    /// The cell in the same row at `col`.
    pub(crate) fn with_col(self, col: usize) -> CellPos {
        CellPos { col, ..self }
    }
}

/// A cell of a numbered line. Ordered the way text runs: by line, then by column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LinePos {
    pub line: LineNo,
    pub col: usize,
}

/// Rows `top..bottom` of the screen (`bottom` is the first row below the range).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RowRange {
    pub(crate) top: usize,
    pub(crate) bottom: usize,
}

impl RowRange {
    pub(crate) fn contains(self, row: usize) -> bool {
        (self.top..self.bottom).contains(&row)
    }

    /// Number of rows.
    pub(crate) fn len(self) -> usize {
        self.bottom - self.top
    }
}

/// Columns `first..=last` of one row (`last` is the last column in the range).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColRange {
    pub first: usize,
    pub last: usize,
}

/// The cursor as the UI draws it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CursorState {
    pub pos: CellPos,
    pub shape: CursorShape,
}
