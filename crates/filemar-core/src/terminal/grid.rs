//! The cell grid of one screen with its scrollback: rows of [`Cell`]s, scrolling inside a region, resizing.
//!
//! Rows carry a `dirty` flag instead of a version: setting a bool is the cheapest possible bookkeeping in the print
//! path; the UI turns dirty rows into new stamps when it draws them ([`Row::stamp`]).

use std::collections::VecDeque;

use super::marks::Marks;

/// Cell attributes (bit flags).
pub mod attrs {
    pub const BOLD: u16 = 1;
    pub const DIM: u16 = 1 << 1;
    pub const ITALIC: u16 = 1 << 2;
    pub const UNDERLINE: u16 = 1 << 3;
    pub const BLINK: u16 = 1 << 4;
    pub const INVERSE: u16 = 1 << 5;
    pub const HIDDEN: u16 = 1 << 6;
    pub const STRIKE: u16 = 1 << 7;
    /// First half of a double-width character.
    pub const WIDE: u16 = 1 << 8;
    /// Second half of a double-width character (holds no character of its own).
    pub const SPACER: u16 = 1 << 9;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Color {
    #[default]
    Default,
    /// 0–15 the ANSI colors, 16–231 the color cube, 232–255 the gray ramp.
    Indexed(u8),
    Rgb(u8, u8, u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub fg: Color,
    pub bg: Color,
    pub attrs: u16,
    /// Zero-width characters drawn with `ch` (combining marks, the rest of an emoji sequence): 0 for none, else
    /// the 1-based index into the row's marks ([`Row::marks`]). It fills the cell's padding: a cell stays 16 bytes.
    pub marks: u16,
}

impl Cell {
    pub const BLANK: Cell = Cell { ch: ' ', fg: Color::Default, bg: Color::Default, attrs: 0, marks: 0 };

    /// An empty cell with the background `bg` (erasing keeps the current background, like xterm).
    pub const fn blank(bg: Color) -> Cell {
        Cell { bg, ..Cell::BLANK }
    }
}

impl Default for Cell {
    fn default() -> Self {
        Cell::BLANK
    }
}

#[derive(Clone, Debug)]
pub struct Row {
    pub cells: Vec<Cell>,
    /// The line continues in the next row (automatic wrap): copying joins them without a line break.
    pub wrapped: bool,
    /// Changed since the UI last drew it.
    pub dirty: bool,
    /// Identity of the row's content, assigned by [`super::Term::stamp_rows`]; equal stamps mean equal content.
    pub stamp: u64,
    /// The zero-width characters of the row's cells, reached through [`Cell::marks`].
    pub(super) marks: Marks,
}

impl Row {
    pub fn new(cols: usize, blank: Cell) -> Row {
        Row { cells: vec![blank; cols], wrapped: false, dirty: true, stamp: 0, marks: Marks::default() }
    }

    /// Clears the row for reuse with `cols` columns (keeps the allocation).
    fn reset(&mut self, cols: usize, blank: Cell) {
        self.cells.clear();
        self.cells.resize(cols, blank);
        self.wrapped = false;
        self.dirty = true;
        self.marks = Marks::default();
    }

    /// Drops trailing blank cells (with the default background and no attributes) and their memory: a history row
    /// keeps only what it shows. A wrapped row stays whole – its blanks are part of the line that goes on.
    pub(super) fn trim(&mut self) {
        if self.wrapped {
            return;
        }
        let len = self.cells.iter().rposition(|c| *c != Cell::BLANK).map_or(0, |i| i + 1);
        self.cells.truncate(len);
        if self.cells.capacity() - len >= TRIM_SLACK {
            self.cells.shrink_to_fit();
        }
        self.compact_marks();
    }

    /// The text of the row without trailing blanks.
    pub fn text_len(&self) -> usize {
        self.cells
            .iter()
            .rposition(|c| c.ch != ' ' || c.attrs & attrs::SPACER != 0 || c.marks != 0)
            .map_or(0, |i| i + 1)
    }
}

/// Unused cells a trimmed row may keep allocated (16 bytes each) before its memory is given back.
const TRIM_SLACK: usize = 8;

/// One screen: `rows` visible rows of `cols` cells and (primary screen only) the lines scrolled off the top. History
/// rows may be shorter than `cols` (the missing cells are blank).
pub struct Grid {
    pub rows: Vec<Row>,
    pub history: VecDeque<Row>,
    pub cols: usize,
    pub max_history: usize,
    /// Lines dropped from the front of the history since the start: absolute line numbers stay stable.
    pub dropped: u64,
}

impl Grid {
    pub fn new(cols: usize, lines: usize, max_history: usize) -> Grid {
        let rows = (0..lines).map(|_| Row::new(cols, Cell::BLANK)).collect();
        Grid { rows, history: VecDeque::new(), cols, max_history, dropped: 0 }
    }

    pub fn lines(&self) -> usize {
        self.rows.len()
    }

    /// A fresh row, reusing the oldest history row's allocation when the history is full.
    fn fresh_row(&mut self, blank: Cell) -> Row {
        if self.max_history > 0 && self.history.len() >= self.max_history {
            return self.new_from_history(blank);
        }
        Row::new(self.cols, blank)
    }

    fn new_from_history(&mut self, blank: Cell) -> Row {
        match self.history.pop_front() {
            Some(mut row) => {
                self.dropped += 1;
                row.reset(self.cols, blank);
                row
            }
            None => Row::new(self.cols, blank),
        }
    }

    fn push_history(&mut self, mut row: Row) {
        if self.max_history == 0 {
            return;
        }
        row.trim();
        if self.history.len() >= self.max_history {
            self.history.pop_front();
            self.dropped += 1;
        }
        self.history.push_back(row);
    }

    /// Scrolls rows `top..bottom` up by `n`: the top rows leave (into the history when `keep`), blank rows enter
    /// at the bottom.
    pub fn scroll_up(&mut self, top: usize, bottom: usize, n: usize, blank: Cell, keep: bool) {
        let n = n.min(bottom - top);
        for _ in 0..n {
            let mut gone = self.rows.remove(top);
            let fresh = if keep {
                let fresh = self.fresh_row(blank);
                self.push_history(gone);
                fresh
            } else {
                gone.reset(self.cols, blank);
                gone
            };
            self.rows.insert(bottom - 1, fresh);
        }
    }

    /// Scrolls rows `top..bottom` down by `n`: the bottom rows leave, blank rows enter at the top.
    pub fn scroll_down(&mut self, top: usize, bottom: usize, n: usize, blank: Cell) {
        let n = n.min(bottom - top);
        for _ in 0..n {
            let mut gone = self.rows.remove(bottom - 1);
            gone.reset(self.cols, blank);
            self.rows.insert(top, gone);
        }
    }

    /// Fills columns `from..to` of `row` with `blank`, repairing double-width characters cut at the edges.
    pub fn erase(&mut self, row: usize, from: usize, to: usize, blank: Cell) {
        let to = to.min(self.cols);
        if from >= to {
            return;
        }
        self.split_wide(row, from);
        self.split_wide(row, to);
        let r = &mut self.rows[row];
        r.cells[from..to].fill(blank);
        r.dirty = true;
        if to == self.cols {
            r.wrapped = false;
        }
    }

    /// Makes `col` a clean cell boundary: a double-width character crossing it is replaced by blanks.
    pub fn split_wide(&mut self, row: usize, col: usize) {
        let r = &mut self.rows[row];
        if col == 0 || col >= r.cells.len() {
            return;
        }
        if r.cells[col].attrs & attrs::SPACER != 0 {
            let bg = r.cells[col - 1].bg;
            r.cells[col - 1] = Cell::blank(bg);
            r.cells[col] = Cell::blank(bg);
            r.dirty = true;
        }
    }

    /// Inserts `n` blanks at `col`, shifting the rest of the row right (cells pushed past the edge are lost).
    pub fn insert_cells(&mut self, row: usize, col: usize, n: usize, blank: Cell) {
        let cols = self.cols;
        if col >= cols {
            return;
        }
        self.split_wide(row, col);
        let n = n.min(cols - col);
        let r = &mut self.rows[row];
        r.cells[col..].rotate_right(n);
        r.cells[col..col + n].fill(blank);
        r.dirty = true;
        self.split_wide(row, cols - 1);
        self.fix_edge(row);
    }

    /// Deletes `n` cells at `col`, shifting the rest of the row left and filling the end with blanks.
    pub fn delete_cells(&mut self, row: usize, col: usize, n: usize, blank: Cell) {
        let cols = self.cols;
        if col >= cols {
            return;
        }
        self.split_wide(row, col);
        let n = n.min(cols - col);
        self.split_wide(row, col + n);
        let r = &mut self.rows[row];
        r.cells[col..].rotate_left(n);
        r.cells[cols - n..].fill(blank);
        r.dirty = true;
    }

    /// A double-width character's first half alone in the last column becomes a blank.
    fn fix_edge(&mut self, row: usize) {
        let r = &mut self.rows[row];
        if let Some(last) = r.cells.last_mut()
            && last.attrs & attrs::WIDE != 0
        {
            *last = Cell::blank(last.bg);
        }
    }

    /// Sets the width of every row (no reflow: longer rows are cut, shorter screen rows padded; history rows stay
    /// short).
    pub fn set_cols(&mut self, cols: usize) {
        if cols == self.cols {
            return;
        }
        self.cols = cols;
        for row in &mut self.rows {
            row.cells.resize(cols, Cell::BLANK);
            row.dirty = true;
        }
        for row in self.history.iter_mut().filter(|r| r.cells.len() > cols) {
            row.cells.truncate(cols);
            row.dirty = true;
        }
        for i in 0..self.rows.len() {
            self.fix_edge(i);
        }
    }

    /// Changes the number of rows. Returns how many rows the content moved down (negative: up), so the cursor can
    /// follow. Shrinking drops empty rows below `cursor` first, then moves rows from the top into the history;
    /// growing brings rows back from the history (when `history` is used) before adding blank rows.
    pub fn set_lines(&mut self, lines: usize, cursor: usize, history: bool) -> isize {
        let old = self.rows.len();
        let mut shift = 0isize;
        if lines < old {
            let excess = old - lines;
            let below = old - 1 - cursor.min(old - 1);
            let from_bottom = excess.min(below);
            self.rows.truncate(old - from_bottom);
            for _ in 0..excess - from_bottom {
                let row = self.rows.remove(0);
                if history {
                    self.push_history(row);
                }
                shift -= 1;
            }
        } else if lines > old {
            let mut add = lines - old;
            while add > 0 && history {
                let Some(mut row) = self.history.pop_back() else { break };
                // History rows may be shorter than the screen (reflow keeps them as they are).
                row.cells.resize(self.cols, Cell::BLANK);
                row.dirty = true;
                self.rows.insert(0, row);
                shift += 1;
                add -= 1;
            }
            let cols = self.cols;
            self.rows.extend((0..add).map(|_| Row::new(cols, Cell::BLANK)));
        }
        shift
    }

    /// Absolute number of the first history line (lines are numbered from the start of the session).
    pub fn first_line(&self) -> u64 {
        self.dropped
    }

    /// The row with absolute line number `abs` (history first, then the visible rows).
    pub fn line(&self, abs: u64) -> Option<&Row> {
        let i = usize::try_from(abs.checked_sub(self.dropped)?).ok()?;
        let h = self.history.len();
        if i < h { self.history.get(i) } else { self.rows.get(i - h) }
    }

    /// Absolute line number of visible row `row` when the view is scrolled back by `scroll` lines.
    pub fn view_line(&self, scroll: usize, row: usize) -> u64 {
        self.dropped + (self.history.len() - scroll.min(self.history.len()) + row) as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_stays_sixteen_bytes() {
        assert_eq!(std::mem::size_of::<Cell>(), 16);
    }

    #[test]
    fn history_rows_keep_only_what_they_show() {
        let mut g = Grid::new(120, 2, 1000);
        let colored = Cell { ch: ' ', bg: Color::Indexed(1), ..Cell::BLANK };
        for n in 0..500 {
            g.rows[0].cells[0].ch = 'a';
            g.rows[0].cells[1] = if n == 0 { colored } else { Cell { ch: 'b', ..Cell::BLANK } };
            g.scroll_up(0, 2, 1, Cell::BLANK, true);
        }
        assert_eq!(g.history.len(), 500);
        let cells: usize = g.history.iter().map(|r| r.cells.capacity()).sum();
        assert!(cells <= 500 * (2 + TRIM_SLACK), "{cells} cells allocated for 500 two-character lines");
        // A colored blank is content; an empty line holds nothing.
        assert_eq!(g.history[0].cells, [Cell { ch: 'a', ..Cell::BLANK }, colored]);
        g.scroll_up(0, 2, 2, Cell::BLANK, true);
        assert!(g.history.back().is_some_and(|r| r.cells.is_empty()));
    }

    #[test]
    fn wrapped_rows_stay_whole_in_the_history() {
        let mut g = Grid::new(10, 2, 10);
        g.rows[0].cells[0].ch = 'a';
        g.rows[0].wrapped = true;
        g.scroll_up(0, 2, 1, Cell::BLANK, true);
        assert_eq!(g.history[0].cells.len(), 10);
    }

    #[test]
    fn a_new_width_keeps_history_rows_short() {
        let mut g = Grid::new(10, 2, 10);
        g.rows[0].cells[0].ch = 'a';
        g.scroll_up(0, 2, 1, Cell::BLANK, true);
        g.set_cols(40);
        assert_eq!(g.history[0].cells.len(), 1);
        assert_eq!(g.rows[0].cells.len(), 40);
        g.set_lines(3, 0, true);
        assert_eq!(g.rows[0].cells.len(), 40, "a row back from the history is padded");
    }
}
