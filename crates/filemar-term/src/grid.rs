//! The cell grid of one screen with its scrollback: rows of [`Cell`]s, scrolling inside a region, resizing.

use super::cell::Cell;
use super::reflow;
use super::row::Row;
use std::collections::VecDeque;

/// One screen: `rows` visible rows of `cols` cells and (primary screen only) the lines scrolled off the top. History
/// rows may be shorter than `cols` (the missing cells are blank).
pub(crate) struct Grid {
    rows: Vec<Row>,
    history: VecDeque<Row>,
    cols: usize,
    max_history: usize,
    /// Lines dropped from the front of the history since the start: absolute line numbers stay stable.
    dropped: u64,
}

impl Grid {
    pub(crate) fn new(cols: usize, lines: usize, max_history: usize) -> Grid {
        let rows = (0..lines).map(|_| Row::new(cols, Cell::BLANK)).collect();
        Grid { rows, history: VecDeque::new(), cols, max_history, dropped: 0 }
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
    pub(crate) fn scroll_up(&mut self, top: usize, bottom: usize, n: usize, blank: Cell, keep: bool) {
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
    pub(crate) fn scroll_down(&mut self, top: usize, bottom: usize, n: usize, blank: Cell) {
        let n = n.min(bottom - top);
        for _ in 0..n {
            let mut gone = self.rows.remove(bottom - 1);
            gone.reset(self.cols, blank);
            self.rows.insert(top, gone);
        }
    }

    /// Fills columns `from..to` of `row` with `blank`, repairing double-width characters cut at the edges.
    pub(crate) fn erase(&mut self, row: usize, from: usize, to: usize, blank: Cell) {
        let to = to.min(self.cols);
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
        if r.cells()[col].attrs & Cell::SPACER != 0 {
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
            && last.attrs & Cell::WIDE != 0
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

    /// Changes the number of rows. Returns how many rows the content moved down (negative: up), so the cursor can
    /// follow. Shrinking drops empty rows below `cursor` first, then moves rows from the top into the history;
    /// growing brings rows back from the history (when `history` is used) before adding blank rows.
    pub(crate) fn set_lines(&mut self, lines: usize, cursor: usize, history: bool) -> isize {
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
                row.cells_mut().resize(self.cols, Cell::BLANK);
                row.touch();
                self.rows.insert(0, row);
                shift += 1;
                add -= 1;
            }
            let cols = self.cols;
            self.rows.extend((0..add).map(|_| Row::new(cols, Cell::BLANK)));
        }
        shift
    }

    /// Rewraps history and screen to `cols` columns and `lines` rows ([`reflow::rewrap`]); `cursor` is (row, column)
    /// on the screen. Returns the cursor's new position.
    pub(crate) fn reflow(&mut self, cols: usize, lines: usize, cursor: (usize, usize)) -> (usize, usize) {
        let history_len = self.history.len();
        let mut old: Vec<Row> = self.history.drain(..).collect();
        old.append(&mut self.rows);
        let rewrapped = reflow::rewrap(old, (history_len + cursor.0, cursor.1), cols, lines);
        let excess = rewrapped.above.len().saturating_sub(self.max_history);
        self.dropped += excess as u64;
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

    /// Absolute number of the first history line (lines are numbered from the start of the session).
    pub(crate) fn first_line(&self) -> u64 {
        self.dropped
    }

    /// The row with absolute line number `abs` (history first, then the visible rows).
    pub(crate) fn line(&self, abs: u64) -> Option<&Row> {
        let i = usize::try_from(abs.checked_sub(self.dropped)?).ok()?;
        let h = self.history.len();
        if i < h { self.history.get(i) } else { self.rows.get(i - h) }
    }

    /// Absolute line number of visible row `row` when the view is scrolled back by `scroll` lines.
    pub(crate) fn view_line(&self, scroll: usize, row: usize) -> u64 {
        self.dropped + (self.history.len() - scroll.min(self.history.len()) + row) as u64
    }

    /// Visible row `row` with the view scrolled back by `scroll` lines.
    pub(crate) fn view_row(&self, scroll: usize, row: usize) -> &Row {
        let abs = self.view_line(scroll, row);
        self.line(abs).unwrap_or(&self.rows[row.min(self.rows.len() - 1)])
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
        self.dropped += self.history.len() as u64;
        self.history.clear();
    }
}
