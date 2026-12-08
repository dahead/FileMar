//! A position among a list's shown items ([`Row`]) and a stretch of them ([`Rows`]). The shown items are a
//! `&[ItemIx]` in display order; a row counts along that order, an [`ItemIx`] names an item of the listing, and
//! indexing the order with a row (`view[row]`) is the one way from the first to the second.

use super::ItemIx;
use std::ops::Index;

/// The position of a shown item in the display order, counted from the first. Not an item index: `view[row]` is the
/// item shown there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Row(u32);

impl Row {
    pub const FIRST: Row = Row(0);

    /// The row at `position` of the display order (a list never shows more than `u32::MAX` items).
    pub const fn new(position: usize) -> Row {
        Row(position as u32)
    }

    /// How many rows come before this one.
    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }

    /// The row `count` rows before this one, the first at most.
    pub fn back(self, count: usize) -> Row {
        Row::new(self.as_usize().saturating_sub(count))
    }

    /// The row `count` rows after this one.
    pub fn forward(self, count: usize) -> Row {
        Row::new(self.as_usize() + count)
    }

    /// How many rows this one lies after `first` (none when it lies before it).
    pub fn since(self, first: Row) -> usize {
        self.as_usize().saturating_sub(first.as_usize())
    }

    /// The item shown in this row of `view`; `None` past its end.
    pub fn item(self, view: &[ItemIx]) -> Option<ItemIx> {
        view.get(self.as_usize()).copied()
    }
}

/// The item shown in a row of the display order.
impl Index<Row> for [ItemIx] {
    type Output = ItemIx;

    fn index(&self, row: Row) -> &ItemIx {
        &self[row.as_usize()]
    }
}

/// The item shown in a row of the display order.
impl Index<Row> for Vec<ItemIx> {
    type Output = ItemIx;

    fn index(&self, row: Row) -> &ItemIx {
        &self[row.as_usize()]
    }
}

/// The rows from `start` up to, not including, `end`, in order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rows {
    start: Row,
    end: Row,
}

impl Rows {
    /// The rows from `start` up to, not including, `end` (none when `end` is not after `start`).
    pub fn new(start: Row, end: Row) -> Rows {
        Rows { start, end: end.max(start) }
    }

    /// Every row of a display order of `count` items.
    pub fn all(count: usize) -> Rows {
        Rows { start: Row::FIRST, end: Row::new(count) }
    }

    pub fn start(&self) -> Row {
        self.start
    }

    /// The row after the last one.
    pub fn end(&self) -> Row {
        self.end
    }

    pub fn len(&self) -> usize {
        self.end.since(self.start)
    }

    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }

    pub fn contains(&self, row: Row) -> bool {
        self.start <= row && row < self.end
    }

    /// The items shown in these rows of `view`.
    pub fn items(self, view: &[ItemIx]) -> &[ItemIx] {
        &view[self.start.as_usize()..self.end.as_usize()]
    }
}

impl Iterator for Rows {
    type Item = Row;

    fn next(&mut self) -> Option<Row> {
        if self.start >= self.end {
            return None;
        }
        let row = self.start;
        self.start = row.forward(1);
        Some(row)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.len(), Some(self.len()))
    }
}

impl DoubleEndedIterator for Rows {
    fn next_back(&mut self) -> Option<Row> {
        if self.start >= self.end {
            return None;
        }
        self.end = self.end.back(1);
        Some(self.end)
    }
}

impl ExactSizeIterator for Rows {}
