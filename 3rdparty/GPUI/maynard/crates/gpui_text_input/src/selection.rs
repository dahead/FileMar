//! The selection of a text field: the selected bytes and which end the caret is at.

use std::ops::Range;

/// The selected bytes (empty at the caret) and whether the caret is at their start.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Selection {
    range: Range<usize>,
    reversed: bool,
}

impl Selection {
    pub(super) fn range(&self) -> Range<usize> {
        self.range.clone()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.range.is_empty()
    }

    /// The caret is at the start of the selection (it was made towards the start).
    pub(super) fn reversed(&self) -> bool {
        self.reversed
    }

    pub(super) fn caret(&self) -> usize {
        if self.reversed {
            self.range.start
        } else {
            self.range.end
        }
    }

    /// The caret at `offset`, nothing selected.
    pub(super) fn collapse(&mut self, offset: usize) {
        self.range = offset..offset;
        self.reversed = false;
    }

    /// Selects `range` with the caret at its end.
    pub(super) fn set(&mut self, range: Range<usize>) {
        self.range = range;
        self.reversed = false;
    }

    /// Selects `range`, the caret staying at the end it was at (an input method's caret in its composition).
    pub(super) fn place(&mut self, range: Range<usize>) {
        self.range = range;
    }

    /// Moves the caret's end to `offset`, keeping the other end; turns around when it passes that end.
    pub(super) fn extend(&mut self, offset: usize) {
        if self.reversed {
            self.range.start = offset;
        } else {
            self.range.end = offset;
        }
        if self.range.end < self.range.start {
            self.reversed = !self.reversed;
            self.range = self.range.end..self.range.start;
        }
    }
}
