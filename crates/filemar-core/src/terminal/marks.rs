//! Zero-width characters drawn with a cell's character: combining marks no precomposed character stands for, and
//! the joiners, variation selectors and joined emoji of an emoji sequence. A row keeps them in a small table that
//! exists only once a cell of the row has some; a cell holds a 1-based index into it ([`Cell::marks`]), so moving
//! cells inside the row moves their marks along.

use super::grid::{Cell, Row};

/// Bytes of zero-width characters one cell keeps; more are dropped (text stacking hundreds of marks on one letter
/// must not grow the row without bound).
const MAX_BYTES: usize = 64;

/// Table entries a row may hold before entries no cell refers to any more (overwritten cells) are dropped.
const MIN_TABLE: usize = 8;

#[derive(Clone, Debug, Default)]
#[expect(clippy::box_collection, reason = "8 bytes in every row (10,000 in the scrollback) instead of a Vec's 24")]
pub(crate) struct Marks(Option<Box<Vec<Box<str>>>>);

impl Row {
    /// The zero-width characters drawn with `cell` of this row ("" for none).
    pub fn marks(&self, cell: &Cell) -> &str {
        let Some(table) = &self.marks.0 else { return "" };
        match cell.marks {
            0 => "",
            i => table.get(usize::from(i) - 1).map_or("", |s| s),
        }
    }

    /// Appends `mark` to the zero-width characters of the cell at `col`.
    pub(crate) fn add_mark(&mut self, col: usize, mark: char) {
        let i = self.cells[col].marks;
        if let Some(entry) = (i != 0).then(|| self.marks.0.as_mut()?.get_mut(usize::from(i) - 1)).flatten() {
            if entry.len() + mark.len_utf8() <= MAX_BYTES {
                let mut s = String::with_capacity(entry.len() + mark.len_utf8());
                s.push_str(entry);
                s.push(mark);
                *entry = s.into_boxed_str();
            }
            return;
        }
        self.set_marks(col, mark.encode_utf8(&mut [0; 4]).into());
    }

    /// Gives the cell at `col` the zero-width characters `marks` (replacing any it had).
    pub(crate) fn set_marks(&mut self, col: usize, marks: Box<str>) {
        let full = self.marks.0.as_ref().is_some_and(|t| t.len() >= self.cells.len().max(MIN_TABLE));
        if full {
            self.compact_marks();
        }
        let table = self.marks.0.get_or_insert_with(Box::default);
        let Ok(index) = u16::try_from(table.len() + 1) else { return };
        table.push(marks);
        self.cells[col].marks = index;
    }

    /// Takes the zero-width characters of `cell` out of the table (the cell keeps a stale index; for cells that move
    /// to another row).
    pub(crate) fn take_marks(&mut self, cell: &Cell) -> Box<str> {
        let Some(table) = &mut self.marks.0 else { return Box::default() };
        match cell.marks {
            0 => Box::default(),
            i => table.get_mut(usize::from(i) - 1).map(std::mem::take).unwrap_or_default(),
        }
    }

    /// Drops the entries no cell refers to and renumbers the rest; a row without marks frees its table.
    pub(crate) fn compact_marks(&mut self) {
        let Some(mut old) = self.marks.0.take() else { return };
        let mut kept: Vec<Box<str>> = Vec::new();
        for cell in &mut self.cells {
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
            self.marks.0 = Some(Box::new(kept));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_follow_their_cell_and_stale_ones_go() {
        let mut row = Row::new(4, Cell::BLANK);
        row.cells[1].ch = 'a';
        row.add_mark(1, '\u{20d7}');
        row.add_mark(1, '\u{20d7}');
        assert_eq!(row.marks(&row.cells[1]), "\u{20d7}\u{20d7}");
        // Overwritten cells leave entries behind; the table stays bounded.
        for _ in 0..100 {
            row.cells[2] = Cell::BLANK;
            row.add_mark(2, '\u{200d}');
        }
        assert!(row.marks.0.as_ref().is_some_and(|t| t.len() <= MIN_TABLE + 1));
        assert_eq!(row.marks(&row.cells[1]), "\u{20d7}\u{20d7}");
        row.cells[1..].rotate_right(1);
        assert_eq!(row.marks(&row.cells[2]), "\u{20d7}\u{20d7}");
    }

    #[test]
    fn a_cell_keeps_a_bounded_number_of_marks() {
        let mut row = Row::new(2, Cell::BLANK);
        for _ in 0..1000 {
            row.add_mark(0, '\u{301}');
        }
        assert!(row.marks(&row.cells[0]).len() <= MAX_BYTES);
    }
}
