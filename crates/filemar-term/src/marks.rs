//! Zero-width characters drawn with a cell's character: combining marks no precomposed character stands for, and
//! the joiners, variation selectors and joined emoji of an emoji sequence. A row keeps them in a small table that
//! exists only once a cell of the row has some; a cell holds a 1-based index into it ([`Cell::marks`]), so moving
//! cells inside the row moves their marks along.

use super::cell::Cell;

/// Bytes of zero-width characters one cell keeps; more are dropped (text stacking hundreds of marks on one letter
/// must not grow the row without bound).
const MAX_BYTES: usize = 64;

/// Table entries a row may hold before entries no cell refers to any more (overwritten cells) are dropped.
const MIN_TABLE: usize = 8;

/// The table of one row; the row's cells are handed in by the row that owns both.
#[derive(Clone, Debug, Default)]
#[expect(clippy::box_collection, reason = "8 bytes in every row (10,000 in the scrollback) instead of a Vec's 24")]
pub(crate) struct Marks(Option<Box<Vec<Box<str>>>>);

impl Marks {
    /// The zero-width characters of the 1-based entry `index` ("" for 0 or an entry that is gone).
    pub(crate) fn get(&self, index: u16) -> &str {
        let Some(table) = &self.0 else { return "" };
        match index {
            0 => "",
            i => table.get(usize::from(i) - 1).map_or("", |s| s),
        }
    }

    /// Appends `mark` to the zero-width characters of `cells[col]`.
    pub(crate) fn add(&mut self, cells: &mut [Cell], col: usize, mark: char) {
        let i = cells[col].marks;
        if let Some(entry) = (i != 0).then(|| self.0.as_mut()?.get_mut(usize::from(i) - 1)).flatten() {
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
        let Ok(index) = u16::try_from(table.len() + 1) else { return };
        table.push(marks);
        cells[col].marks = index;
    }

    /// Takes the entry `index` out of the table (the cell keeps a stale index; for cells that move to another row).
    pub(crate) fn take(&mut self, index: u16) -> Box<str> {
        let Some(table) = &mut self.0 else { return Box::default() };
        match index {
            0 => Box::default(),
            i => table.get_mut(usize::from(i) - 1).map(std::mem::take).unwrap_or_default(),
        }
    }

    /// Drops the entries no cell of `cells` refers to and renumbers the rest; without marks the table is freed.
    pub(crate) fn compact(&mut self, cells: &mut [Cell]) {
        let Some(mut old) = self.0.take() else { return };
        let mut kept: Vec<Box<str>> = Vec::new();
        for cell in cells {
            if cell.marks == 0 {
                continue;
            }
            let entry = old.get_mut(usize::from(cell.marks) - 1).map(std::mem::take).unwrap_or_default();
            if entry.is_empty() {
                cell.marks = 0;
            } else {
                kept.push(entry);
                cell.marks = kept.len() as u16;
            }
        }
        if !kept.is_empty() {
            self.0 = Some(Box::new(kept));
        }
    }
}
