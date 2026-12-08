//! Zero-width characters drawn with a cell's character: combining marks no precomposed character stands for, and
//! the joiners, variation selectors and joined emoji of an emoji sequence. A row keeps them in a small table that
//! exists only once a cell of the row has some; a cell refers to its entry by a [`MarkRef`], so moving
//! cells inside the row moves their marks along.

use super::cell::Cell;
use std::num::NonZeroU16;

/// Bytes of zero-width characters one cell keeps; more are dropped (text stacking hundreds of marks on one letter
/// must not grow the row without bound).
const MAX_BYTES: usize = 64;

/// Table entries a row may hold before entries no cell refers to any more (overwritten cells) are dropped.
const MIN_TABLE: usize = 8;

/// A cell's reference to its entry in the table of its row. A cell without zero-width characters has none; kept
/// non-zero so that "none" costs the cell no extra byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct MarkRef(NonZeroU16);

impl MarkRef {
    /// The reference to entry `index` of a table (counted from 0); `None` beyond what a reference can count.
    pub(crate) fn to(index: usize) -> Option<MarkRef> {
        u16::try_from(index + 1).ok().and_then(NonZeroU16::new).map(MarkRef)
    }

    /// The entry referred to (counted from 0).
    pub(crate) fn index(self) -> usize {
        usize::from(self.0.get()) - 1
    }
}

/// The table of one row; the row's cells are handed in by the row that owns both.
#[derive(Clone, Debug, Default)]
#[expect(clippy::box_collection, reason = "8 bytes in every row (10,000 in the scrollback) instead of a Vec's 24")]
pub(crate) struct Marks(Option<Box<Vec<Box<str>>>>);

impl Marks {
    /// The zero-width characters `mark` refers to; `None` for an entry that is gone.
    pub(crate) fn get(&self, mark: MarkRef) -> Option<&str> {
        self.0.as_ref()?.get(mark.index()).map(|entry| &**entry).filter(|entry| !entry.is_empty())
    }

    /// Appends `mark` to the zero-width characters of `cells[col]`.
    pub(crate) fn add(&mut self, cells: &mut [Cell], col: usize, mark: char) {
        if let Some(entry) = cells[col].marks.and_then(|m| self.0.as_mut()?.get_mut(m.index())) {
            if entry.len() + mark.len_utf8() <= MAX_BYTES {
                let mut s = String::with_capacity(entry.len() + mark.len_utf8());
                s.push_str(entry);
                s.push(mark);
                *entry = s.into_boxed_str();
            }
            return;
        }
        self.set(cells, col, mark.encode_utf8(&mut [0; 4]).into());
    }

    /// Gives `cells[col]` the zero-width characters `marks` (replacing any it had).
    pub(crate) fn set(&mut self, cells: &mut [Cell], col: usize, marks: Box<str>) {
        let full = self.0.as_ref().is_some_and(|t| t.len() >= cells.len().max(MIN_TABLE));
        if full {
            self.compact(cells);
        }
        let table = self.0.get_or_insert_with(Box::default);
        let Some(mark) = MarkRef::to(table.len()) else { return };
        table.push(marks);
        cells[col].marks = Some(mark);
    }

    /// Takes the entry `mark` refers to out of the table (the cell keeps a stale reference; for cells that move to
    /// another row); `None` for an entry that is gone.
    pub(crate) fn take(&mut self, mark: MarkRef) -> Option<Box<str>> {
        self.0.as_mut()?.get_mut(mark.index()).map(std::mem::take).filter(|entry| !entry.is_empty())
    }

    /// Drops the entries no cell of `cells` refers to and renumbers the rest; without marks the table is freed.
    pub(crate) fn compact(&mut self, cells: &mut [Cell]) {
        let Some(mut old) = self.0.take() else { return };
        let mut kept: Vec<Box<str>> = Vec::new();
        for cell in cells {
            let Some(mark) = cell.marks else { continue };
            let entry = old.get_mut(mark.index()).map(std::mem::take).unwrap_or_default();
            cell.marks = if entry.is_empty() {
                None
            } else {
                kept.push(entry);
                MarkRef::to(kept.len() - 1)
            };
        }
        if !kept.is_empty() {
            self.0 = Some(Box::new(kept));
        }
    }
}
