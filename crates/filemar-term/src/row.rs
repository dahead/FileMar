//! One row of a screen or of the scrollback: its cells, whether the line goes on in the next row, and the
//! bookkeeping the UI draws by. Rows carry a `dirty` flag instead of a version: setting a bool is the cheapest
//! possible bookkeeping in the print path; the UI turns dirty rows into new stamps when it draws them
//! ([`Row::stamp`]).

use super::cell::Cell;
use super::marks::Marks;

/// Unused cells a trimmed row may keep allocated (16 bytes each) before its memory is given back.
const TRIM_SLACK: usize = 8;

#[derive(Debug)]
pub struct Row {
    cells: Vec<Cell>,
    /// The line continues in the next row (automatic wrap): copying joins them without a line break.
    wrapped: bool,
    /// Changed since the UI last drew it.
    dirty: bool,
    /// Identity of the row's content, assigned when the UI draws it; equal stamps mean equal content.
    stamp: u64,
    /// The zero-width characters of the row's cells ([`Row::marks`]).
    marks: Marks,
}

impl Clone for Row {
    fn clone(&self) -> Row {
        Row {
            cells: self.cells.clone(),
            wrapped: self.wrapped,
            dirty: self.dirty,
            stamp: self.stamp,
            marks: self.marks.clone(),
        }
    }

    /// Keeps the cells' allocation: the UI copies each changed row out of the emulator once per frame.
    fn clone_from(&mut self, source: &Row) {
        self.cells.clone_from(&source.cells);
        self.wrapped = source.wrapped;
        self.dirty = source.dirty;
        self.stamp = source.stamp;
        self.marks.clone_from(&source.marks);
    }
}

impl Row {
    pub fn new(cols: usize, blank: Cell) -> Row {
        Row { cells: vec![blank; cols], wrapped: false, dirty: true, stamp: 0, marks: Marks::default() }
    }

    pub fn cells(&self) -> &[Cell] {
        &self.cells
    }

    /// The cells to change; whoever changes what the row shows also calls [`Row::touch`].
    pub(crate) fn cells_mut(&mut self) -> &mut Vec<Cell> {
        &mut self.cells
    }

    /// Identity of the row's content ([`super::term::Term::stamp_rows`]); equal stamps mean equal content.
    pub fn stamp(&self) -> u64 {
        self.stamp
    }

    /// The zero-width characters drawn with `cell` of this row, if it has any.
    pub fn marks(&self, cell: &Cell) -> Option<&str> {
        self.marks.get(cell.marks?)
    }

    pub(crate) fn is_wrapped(&self) -> bool {
        self.wrapped
    }

    pub(crate) fn set_wrapped(&mut self, wrapped: bool) {
        self.wrapped = wrapped;
    }

    /// The row changed: the UI draws it again.
    pub(crate) fn touch(&mut self) {
        self.dirty = true;
    }

    /// Gives a changed (or never stamped) row the stamp `next`; false when it keeps its stamp.
    pub(crate) fn restamp(&mut self, next: u64) -> bool {
        if !self.dirty && self.stamp != 0 {
            return false;
        }
        self.dirty = false;
        self.stamp = next;
        true
    }

    /// Clears the row for reuse with `cols` columns (keeps the allocation).
    pub(crate) fn reset(&mut self, cols: usize, blank: Cell) {
        self.cells.clear();
        self.cells.resize(cols, blank);
        self.wrapped = false;
        self.dirty = true;
        self.marks = Marks::default();
    }

    /// Drops trailing blank cells (with the default background and no attributes) and their memory: a history row
    /// keeps only what it shows. A wrapped row stays whole – its blanks are part of the line that goes on.
    pub(crate) fn trim(&mut self) {
        if self.wrapped {
            return;
        }
        let len = self.cells.iter().rposition(|c| *c != Cell::BLANK).map_or(0, |i| i + 1);
        self.cells.truncate(len);
        if self.cells.capacity() - len >= TRIM_SLACK {
            self.cells.shrink_to_fit();
        }
        self.marks.compact(&mut self.cells);
    }

    /// The text of the row without trailing blanks.
    pub(crate) fn text_len(&self) -> usize {
        self.cells.iter().rposition(|c| c.ch != ' ' || c.is_tail() || c.marks.is_some()).map_or(0, |i| i + 1)
    }

    /// Appends `mark` to the zero-width characters of the cell at `col`.
    pub(crate) fn add_mark(&mut self, col: usize, mark: char) {
        self.marks.add(&mut self.cells, col, mark);
    }

    /// Gives the cell at `col` the zero-width characters `marks` (replacing any it had).
    pub(crate) fn set_marks(&mut self, col: usize, marks: Box<str>) {
        self.marks.set(&mut self.cells, col, marks);
    }

    /// Takes the zero-width characters of `cell` out of the row, if it has any (the cell keeps a stale reference;
    /// for cells that move to another row).
    pub(crate) fn take_marks(&mut self, cell: &Cell) -> Option<Box<str>> {
        self.marks.take(cell.marks?)
    }
}
