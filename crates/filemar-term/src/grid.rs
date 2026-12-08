//! The cell grid of one screen with its scrollback: rows of [`Cell`]s, scrolling inside a region, resizing.

use super::cell::{Cell, Width};
use super::pos::{CellPos, LineNo, RowRange};
use super::reflow;
use super::row::Row;
use std::collections::VecDeque;
use std::ops::Range;

/// Where the rows scrolled off the top of a region go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Leaving {
    /// Into the scrollback (a full-screen region of the primary screen).
    ToHistory,
    /// Nowhere: they are blanked and come back at the bottom.
    Discard,
}

/// One screen: `rows` visible rows of `cols` cells and (primary screen only) the lines scrolled off the top. History
/// rows may be shorter than `cols` (the missing cells are blank).
pub(crate) struct Grid {
    rows: Vec<Row>,
    history: VecDeque<Row>,
    cols: usize,
    max_history: usize,
    /// Number of the oldest line kept: it grows with every line dropped from the front of the history, so the
    /// numbers of the lines that stay do not change.
    first: LineNo,
}

impl Grid {
    pub(crate) fn new(cols: usize, lines: usize, max_history: usize) -> Grid {
        let rows = (0..lines).map(|_| Row::new(cols, Cell::BLANK)).collect();
        Grid { rows, history: VecDeque::new(), cols, max_history, first: LineNo::default() }
    }

    pub(crate) fn cols(&self) -> usize {
        self.cols
    }

    pub(crate) fn lines(&self) -> usize {
        self.rows.len()
    }

    pub(crate) fn history_len(&self) -> usize {
        self.history.len()
    }

    /// Visible row `row`.
    pub(crate) fn row(&self, row: usize) -> &Row {
        &self.rows[row]
    }

    pub(crate) fn row_mut(&mut self, row: usize) -> &mut Row {
        &mut self.rows[row]
    }

    /// The visible rows.
    pub(crate) fn rows_mut(&mut self) -> &mut [Row] {
        &mut self.rows
    }

    /// Blank visible rows (RIS); the history stays.
    pub(crate) fn reset_screen(&mut self) {
        let (cols, lines) = (self.cols, self.rows.len());
        self.rows = (0..lines).map(|_| Row::new(cols, Cell::BLANK)).collect();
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
                self.first = self.first.plus(1);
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
            self.first = self.first.plus(1);
        }
        self.history.push_back(row);
    }

    /// Scrolls the rows of `region` up by `n`: the top rows leave as `leaving` says, blank rows enter at the bottom.
    pub(crate) fn scroll_up(&mut self, region: RowRange, n: usize, blank: Cell, leaving: Leaving) {
        for _ in 0..n.min(region.len()) {
            let mut gone = self.rows.remove(region.top);
            let fresh = match leaving {
                Leaving::ToHistory => {
                    let fresh = self.fresh_row(blank);
                    self.push_history(gone);
                    fresh
                }
                Leaving::Discard => {
                    gone.reset(self.cols, blank);
                    gone
                }
            };
            self.rows.insert(region.bottom - 1, fresh);
        }
    }

    /// Scrolls the rows of `region` down by `n`: the bottom rows leave, blank rows enter at the top.
    pub(crate) fn scroll_down(&mut self, region: RowRange, n: usize, blank: Cell) {
        for _ in 0..n.min(region.len()) {
            let mut gone = self.rows.remove(region.bottom - 1);
            gone.reset(self.cols, blank);
            self.rows.insert(region.top, gone);
        }
    }

    /// Fills the columns `cols` of `row` with `blank`, repairing double-width characters cut at the edges.
    pub(crate) fn erase(&mut self, row: usize, cols: Range<usize>, blank: Cell) {
        let (from, to) = (cols.start, cols.end.min(self.cols));
        if from >= to {
            return;
        }
        self.split_wide(row, from);
        self.split_wide(row, to);
        let r = &mut self.rows[row];
        r.cells_mut()[from..to].fill(blank);
        r.touch();
        if to == self.cols {
            r.set_wrapped(false);
        }
    }

    /// Makes `col` a clean cell boundary: a double-width character crossing it is replaced by blanks.
    pub(crate) fn split_wide(&mut self, row: usize, col: usize) {
        let r = &mut self.rows[row];
        if col == 0 || col >= r.cells().len() {
            return;
        }
        if r.cells()[col].is_tail() {
            let cells = r.cells_mut();
            let bg = cells[col - 1].bg;
            cells[col - 1] = Cell::blank(bg);
            cells[col] = Cell::blank(bg);
            r.touch();
        }
    }

    /// Inserts `n` blanks at `col`, shifting the rest of the row right (cells pushed past the edge are lost).
    pub(crate) fn insert_cells(&mut self, row: usize, col: usize, n: usize, blank: Cell) {
        let cols = self.cols;
        if col >= cols {
            return;
        }
        self.split_wide(row, col);
        let n = n.min(cols - col);
        let r = &mut self.rows[row];
        let cells = r.cells_mut();
        cells[col..].rotate_right(n);
        cells[col..col + n].fill(blank);
        r.touch();
        self.split_wide(row, cols - 1);
        self.fix_edge(row);
    }

    /// Deletes `n` cells at `col`, shifting the rest of the row left and filling the end with blanks.
    pub(crate) fn delete_cells(&mut self, row: usize, col: usize, n: usize, blank: Cell) {
        let cols = self.cols;
        if col >= cols {
            return;
        }
        self.split_wide(row, col);
        let n = n.min(cols - col);
        self.split_wide(row, col + n);
        let r = &mut self.rows[row];
        let cells = r.cells_mut();
        cells[col..].rotate_left(n);
        cells[cols - n..].fill(blank);
        r.touch();
    }

    /// A double-width character's first half alone in the last column becomes a blank.
    fn fix_edge(&mut self, row: usize) {
        if let Some(last) = self.rows[row].cells_mut().last_mut()
            && last.width() == Width::WideHead
        {
            *last = Cell::blank(last.bg);
        }
    }

    /// Sets the width of every row (no reflow: longer rows are cut, shorter screen rows padded; history rows stay
    /// short).
    pub(crate) fn set_cols(&mut self, cols: usize) {
        if cols == self.cols {
            return;
        }
        self.cols = cols;
        for row in &mut self.rows {
            row.cells_mut().resize(cols, Cell::BLANK);
            row.touch();
        }
        for row in self.history.iter_mut().filter(|r| r.cells().len() > cols) {
            row.cells_mut().truncate(cols);
            row.touch();
        }
        for i in 0..self.rows.len() {
            self.fix_edge(i);
        }
    }

    /// Changes the number of rows without the history (the alternate screen's way; the primary one reflows).
    /// Returns how many rows the content moved down (negative: up), so the cursor can follow. Shrinking drops empty
    /// rows below `cursor` first, then rows from the top; growing adds blank rows.
    pub(crate) fn set_lines(&mut self, lines: usize, cursor: usize) -> isize {
        let old = self.rows.len();
        let mut shift = 0isize;
        if lines < old {
            let excess = old - lines;
            let below = old - 1 - cursor.min(old - 1);
            let from_bottom = excess.min(below);
            self.rows.truncate(old - from_bottom);
            let from_top = excess - from_bottom;
            self.rows.drain(..from_top);
            shift -= from_top as isize;
        } else if lines > old {
            let cols = self.cols;
            self.rows.extend((0..lines - old).map(|_| Row::new(cols, Cell::BLANK)));
        }
        shift
    }

    /// Rewraps history and screen to `cols` columns and `lines` rows ([`reflow::rewrap`]); `cursor` is the cursor's
    /// cell on the screen. Returns the cursor's new cell.
    pub(crate) fn reflow(&mut self, cols: usize, lines: usize, cursor: CellPos) -> CellPos {
        let history_len = self.history.len();
        let mut old: Vec<Row> = self.history.drain(..).collect();
        old.append(&mut self.rows);
        let rewrapped = reflow::rewrap(old, cursor.with_row(history_len + cursor.row), cols, lines);
        let excess = rewrapped.above.len().saturating_sub(self.max_history);
        self.first = self.first.plus(excess);
        self.history = rewrapped
            .above
            .into_iter()
            .skip(excess)
            .map(|mut row| {
                row.trim();
                row
            })
            .collect();
        self.rows = rewrapped.screen;
        self.cols = cols;
        rewrapped.cursor
    }

    /// Number of the oldest line kept (lines are numbered from the start of the session).
    pub(crate) fn first_line(&self) -> LineNo {
        self.first
    }

    /// The row of line `line` (history first, then the visible rows).
    pub(crate) fn line(&self, line: LineNo) -> Option<&Row> {
        let i = line.below(self.first)?;
        let h = self.history.len();
        if i < h { self.history.get(i) } else { self.rows.get(i - h) }
    }

    /// Number of the line in visible row `row` when the view is scrolled back by `scroll` lines.
    pub(crate) fn view_line(&self, scroll: usize, row: usize) -> LineNo {
        self.first.plus(self.history.len() - scroll.min(self.history.len()) + row)
    }

    /// Visible row `row` with the view scrolled back by `scroll` lines.
    pub(crate) fn view_row(&self, scroll: usize, row: usize) -> &Row {
        let line = self.view_line(scroll, row);
        self.line(line).unwrap_or(&self.rows[row.min(self.rows.len() - 1)])
    }

    /// Gives every dirty row among the visible ones (scrolled back by `scroll`) a new stamp, counting from `next`;
    /// returns the next free stamp.
    pub(crate) fn stamp_rows(&mut self, scroll: usize, mut next: u64) -> u64 {
        let h = self.history.len();
        let start = h - scroll.min(h);
        let lines = self.rows.len();
        for i in start..start + lines {
            let row = if i < h { &mut self.history[i] } else { &mut self.rows[i - h] };
            if row.restamp(next) {
                next += 1;
            }
        }
        next
    }

    /// Drops the scrollback.
    pub(crate) fn clear_history(&mut self) {
        self.first = self.first.plus(self.history.len());
        self.history.clear();
    }
}
