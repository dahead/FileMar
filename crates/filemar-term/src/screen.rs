//! What the terminal shows: the primary screen (with the scrollback) and the alternate one, the modes that decide
//! which one is shown and how it is addressed, the scroll region and the tab stops.

use super::cell::Cell;
use super::grid::{Grid, Leaving};
use super::modes::{Modes, ScreenKind};
use super::pos::{CellPos, LineNo, RowRange};
use super::row::Row;
use std::ops::Range;

pub(crate) struct Screen {
    primary: Grid,
    alt: Grid,
    modes: Modes,
    /// The scroll region.
    region: RowRange,
    tabs: Vec<bool>,
    /// The stamp the next changed row gets ([`Screen::stamp_rows`]).
    next_stamp: u64,
}

impl Screen {
    pub(crate) fn new(cols: usize, lines: usize, scrollback: usize) -> Screen {
        Screen {
            primary: Grid::new(cols, lines, scrollback),
            alt: Grid::new(cols, lines, 0),
            modes: Modes::default(),
            region: RowRange { top: 0, bottom: lines },
            tabs: default_tabs(cols),
            next_stamp: 1,
        }
    }

    /// The grid shown (the alternate one while a full-screen program runs).
    pub(crate) fn grid(&self) -> &Grid {
        match self.modes.screen {
            ScreenKind::Primary => &self.primary,
            ScreenKind::Alternate => &self.alt,
        }
    }

    pub(crate) fn grid_mut(&mut self) -> &mut Grid {
        match self.modes.screen {
            ScreenKind::Primary => &mut self.primary,
            ScreenKind::Alternate => &mut self.alt,
        }
    }

    pub(crate) fn cols(&self) -> usize {
        self.primary.cols()
    }

    pub(crate) fn lines(&self) -> usize {
        self.primary.lines()
    }

    pub(crate) fn modes(&self) -> &Modes {
        &self.modes
    }

    /// The modes to change; switching screens goes through [`Screen::switch`].
    pub(crate) fn modes_mut(&mut self) -> &mut Modes {
        &mut self.modes
    }

    /// The scroll region.
    pub(crate) fn region(&self) -> RowRange {
        self.region
    }

    pub(crate) fn set_region(&mut self, region: RowRange) {
        self.region = region;
    }

    /// The rows the cursor may reach: the scroll region in origin mode, else the screen.
    pub(crate) fn row_bounds(&self) -> RowRange {
        if self.modes.origin { self.region } else { RowRange { top: 0, bottom: self.lines() } }
    }

    /// Scrolls the region up; lines leaving the top of a full-screen region go to the scrollback.
    pub(crate) fn scroll_up(&mut self, n: usize, blank: Cell) {
        let region = self.region;
        let leaving = match self.modes.screen {
            ScreenKind::Primary if region.top == 0 => Leaving::ToHistory,
            ScreenKind::Primary | ScreenKind::Alternate => Leaving::Discard,
        };
        self.grid_mut().scroll_up(region, n, blank, leaving);
    }

    pub(crate) fn scroll_down(&mut self, n: usize, blank: Cell) {
        let region = self.region;
        self.grid_mut().scroll_down(region, n, blank);
    }

    pub(crate) fn set_tab(&mut self, col: usize) {
        self.tabs[col] = true;
    }

    pub(crate) fn clear_tab(&mut self, col: usize) {
        self.tabs[col] = false;
    }

    pub(crate) fn clear_tabs(&mut self) {
        self.tabs.fill(false);
    }

    /// The next tab stop right of `col` (the last column if there is none).
    pub(crate) fn next_tab(&self, col: usize) -> usize {
        let cols = self.cols();
        (col + 1..cols).find(|&c| self.tabs[c]).unwrap_or(cols - 1)
    }

    /// The previous tab stop left of `col` (the first column if there is none).
    pub(crate) fn prev_tab(&self, col: usize) -> usize {
        (0..col).rev().find(|&c| self.tabs[c]).unwrap_or(0)
    }

    /// Shows screen `to` (the alternate one emptied with `blank`); every row of the screen shown is drawn again.
    pub(crate) fn switch(&mut self, to: ScreenKind, blank: Cell) {
        self.modes.screen = to;
        match to {
            ScreenKind::Primary => {}
            ScreenKind::Alternate => {
                let (lines, cols) = (self.lines(), self.cols());
                for row in 0..lines {
                    self.alt.erase(row, 0..cols, blank);
                }
            }
        }
        for row in self.grid_mut().rows_mut() {
            row.touch();
        }
    }

    /// Rewraps the primary screen to the new size; `at` is its cursor. Returns the cursor's new position.
    pub(crate) fn reflow_primary(&mut self, cols: usize, lines: usize, at: CellPos) -> CellPos {
        let at = at.with_row(at.row.min(self.primary.lines() - 1));
        self.primary.reflow(cols, lines, at)
    }

    /// Cuts or pads the alternate screen to the new size (its cursor on row `cursor_row`) and resets the scroll
    /// region and the tab stops. Returns how many rows the alternate screen's content moved down.
    pub(crate) fn fit_alt(&mut self, cols: usize, lines: usize, cursor_row: usize) -> isize {
        self.alt.set_cols(cols);
        let shift = self.alt.set_lines(lines, cursor_row);
        self.region = RowRange { top: 0, bottom: lines };
        self.tabs = default_tabs(cols);
        shift
    }

    /// Lines in the scrollback of the screen shown (none on the alternate screen).
    pub(crate) fn history_len(&self) -> usize {
        self.grid().history_len()
    }

    pub(crate) fn view_row(&self, scroll: usize, row: usize) -> &Row {
        self.grid().view_row(scroll, row)
    }

    pub(crate) fn view_line(&self, scroll: usize, row: usize) -> LineNo {
        self.grid().view_line(scroll, row)
    }

    pub(crate) fn line(&self, line: LineNo) -> Option<&Row> {
        self.grid().line(line)
    }

    /// The numbers of the lines that still exist (scrollback and screen).
    pub(crate) fn line_range(&self) -> Range<LineNo> {
        let g = self.grid();
        g.first_line()..g.first_line().plus(g.history_len() + g.lines())
    }

    /// Gives every dirty row among the visible ones a new stamp.
    pub(crate) fn stamp_rows(&mut self, scroll: usize) {
        let next = self.next_stamp;
        self.next_stamp = self.grid_mut().stamp_rows(scroll, next);
    }

    /// Drops the scrollback of the primary screen.
    pub(crate) fn clear_history(&mut self) {
        self.primary.clear_history();
    }

    /// Back to the initial state (RIS), keeping size, scrollback and the stamps.
    pub(crate) fn reset(&mut self) {
        let (cols, lines) = (self.cols(), self.lines());
        self.primary.reset_screen();
        self.alt = Grid::new(cols, lines, 0);
        self.modes = Modes::default();
        self.region = RowRange { top: 0, bottom: lines };
        self.tabs = default_tabs(cols);
    }
}

fn default_tabs(cols: usize) -> Vec<bool> {
    (0..cols).map(|c| c > 0 && c % 8 == 0).collect()
}
