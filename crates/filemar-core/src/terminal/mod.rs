//! A VT/xterm terminal emulator without UI: bytes from a shell go in ([`Term::feed`]), a grid of cells with
//! colors and attributes, a cursor and scrollback come out. Escape sequences are split by `vtparse`; what they do
//! is in [`perform`] (printing, C0 controls, ESC, OSC) and [`csi`] (cursor movement, erasing, modes, colors).
//! [`input`] turns keys and mouse events into the bytes a shell expects, [`shell`] holds what filemar knows about
//! shells.

mod csi;
mod grid;
pub mod input;
mod marks;
mod perform;
mod reflow;
pub mod shell;

pub use grid::{Cell, Color, Row, attrs};

use grid::Grid;

/// Lines kept in the scrollback of the primary screen.
pub const DEFAULT_SCROLLBACK: usize = 10_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MouseMode {
    #[default]
    Off,
    /// Presses and releases (mode 1000).
    Click,
    /// Also motion while a button is down (1002).
    Drag,
    /// All motion (1003).
    Motion,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorShape {
    #[default]
    Block,
    Underline,
    Bar,
}

/// Terminal modes set by the running program.
#[derive(Clone, Copy, Debug)]
pub struct Modes {
    /// Cursor keys send `ESC O A` instead of `ESC [ A` (DECCKM).
    pub(crate) app_cursor: bool,
    pub(crate) app_keypad: bool,
    pub(crate) autowrap: bool,
    /// Cursor addressing relative to the scroll region (DECOM).
    pub origin: bool,
    pub insert: bool,
    /// Line feed also returns the carriage (LNM).
    pub(crate) newline: bool,
    pub(crate) bracketed_paste: bool,
    pub cursor_visible: bool,
    pub mouse: MouseMode,
    /// Mouse reports in the SGR format (1006).
    pub(crate) sgr_mouse: bool,
    pub(crate) focus_events: bool,
    pub alt_screen: bool,
}

impl Default for Modes {
    fn default() -> Self {
        Modes {
            app_cursor: false,
            app_keypad: false,
            autowrap: true,
            origin: false,
            insert: false,
            newline: false,
            bracketed_paste: false,
            cursor_visible: true,
            mouse: MouseMode::Off,
            sgr_mouse: false,
            focus_events: false,
            alt_screen: false,
        }
    }
}

/// Colors and attributes new characters get (set by SGR).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Pen {
    pub fg: Color,
    pub bg: Color,
    pub attrs: u16,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Cursor {
    pub row: usize,
    pub col: usize,
    pub pen: Pen,
    /// The last column was written: the next character wraps first (xterm's delayed wrap).
    pub(crate) pending_wrap: bool,
}

/// What DECSC saves.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Saved {
    pub cursor: Cursor,
    pub origin: bool,
    pub(crate) charsets: [bool; 2],
    pub(crate) gl: usize,
}

pub struct Term {
    parser: Option<vtparse::VTParser>,
    primary: Grid,
    alt: Grid,
    pub(crate) cursor: Cursor,
    pub(crate) saved: [Saved; 2],
    /// Scroll region, rows `top..bottom`.
    pub(crate) top: usize,
    pub(crate) bottom: usize,
    pub(crate) modes: Modes,
    pub(crate) tabs: Vec<bool>,
    /// G0/G1 use the DEC line drawing set; `gl` is the active one (SI/SO).
    pub(crate) charsets: [bool; 2],
    pub(crate) gl: usize,
    pub(crate) last_char: char,
    /// A zero-width joiner was just added to a cell: the next character joins that cell too.
    pub(crate) joining: bool,
    pub(crate) cursor_shape: CursorShape,
    pub(crate) title: String,
    pub(crate) cwd: Option<String>,
    /// This computer's host names: a folder report naming another host (a shell that went to a server by ssh) is
    /// not taken as a local folder.
    pub(crate) local_hosts: Vec<String>,
    /// Replies to queries (cursor position, device attributes), to be written back to the shell.
    pub(crate) responses: Vec<u8>,
    pub(crate) bell: bool,
    next_stamp: u64,
}

impl Term {
    pub fn new(cols: usize, lines: usize, scrollback: usize) -> Term {
        let (cols, lines) = (cols.max(2), lines.max(1));
        Term {
            parser: Some(vtparse::VTParser::new()),
            primary: Grid::new(cols, lines, scrollback),
            alt: Grid::new(cols, lines, 0),
            cursor: Cursor::default(),
            saved: Default::default(),
            top: 0,
            bottom: lines,
            modes: Modes::default(),
            tabs: default_tabs(cols),
            charsets: [false; 2],
            gl: 0,
            last_char: ' ',
            joining: false,
            cursor_shape: CursorShape::Block,
            title: String::new(),
            cwd: None,
            local_hosts: Vec::new(),
            responses: Vec::new(),
            bell: false,
            next_stamp: 1,
        }
    }

    /// Processes output of the shell.
    pub fn feed(&mut self, bytes: &[u8]) {
        let Some(mut parser) = self.parser.take() else { return };
        parser.parse(bytes, self);
        self.parser = Some(parser);
    }

    pub fn cols(&self) -> usize {
        self.primary.cols
    }

    pub fn lines(&self) -> usize {
        self.primary.lines()
    }

    pub fn modes(&self) -> &Modes {
        &self.modes
    }

    /// Window title set by the program (OSC 0/2); empty if none.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Sets this computer's host names (from the platform): a folder report from any other host is ignored.
    pub fn set_local_hosts(&mut self, hosts: Vec<String>) {
        self.local_hosts = hosts;
    }

    /// Working folder last reported by the shell (OSC 7) for this computer, if it does.
    pub fn cwd(&self) -> Option<&str> {
        self.cwd.as_deref()
    }

    /// Cursor row, column and shape.
    pub fn cursor(&self) -> (usize, usize, CursorShape) {
        (self.cursor.row, self.cursor.col.min(self.cols() - 1), self.cursor_shape)
    }

    /// Replies to send to the shell (empty most of the time).
    pub fn take_responses(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.responses)
    }

    pub(crate) fn grid(&self) -> &Grid {
        if self.modes.alt_screen { &self.alt } else { &self.primary }
    }

    pub(crate) fn grid_mut(&mut self) -> &mut Grid {
        if self.modes.alt_screen { &mut self.alt } else { &mut self.primary }
    }

    /// Lines in the scrollback of the visible screen (none on the alternate screen).
    pub fn history_len(&self) -> usize {
        self.grid().history.len()
    }

    /// Visible row `row` with the view scrolled back by `scroll` lines.
    pub fn view_row(&self, scroll: usize, row: usize) -> &Row {
        let g = self.grid();
        let abs = g.view_line(scroll, row);
        g.line(abs).unwrap_or(&g.rows[row.min(g.rows.len() - 1)])
    }

    /// Absolute line number of visible row `row` scrolled back by `scroll` (stable while output scrolls).
    pub fn view_line(&self, scroll: usize, row: usize) -> u64 {
        self.grid().view_line(scroll, row)
    }

    /// The row with absolute line number `abs`.
    pub fn line(&self, abs: u64) -> Option<&Row> {
        self.grid().line(abs)
    }

    /// Absolute line numbers that still exist: `first..end`.
    pub fn line_range(&self) -> (u64, u64) {
        let g = self.grid();
        (g.first_line(), g.first_line() + (g.history.len() + g.rows.len()) as u64)
    }

    /// Gives every dirty row among the visible ones a new stamp. Called by the UI before drawing.
    pub fn stamp_rows(&mut self, scroll: usize) {
        let mut next = self.next_stamp;
        let grid = self.grid_mut();
        let h = grid.history.len();
        let start = h - scroll.min(h);
        let lines = grid.rows.len();
        for i in start..start + lines {
            let row = if i < h { &mut grid.history[i] } else { &mut grid.rows[i - h] };
            if row.dirty || row.stamp == 0 {
                row.dirty = false;
                row.stamp = next;
                next += 1;
            }
        }
        self.next_stamp = next;
    }

    /// Text between two cells (absolute line, column), both included; wrapped rows are joined without a break.
    pub fn text(&self, from: (u64, usize), to: (u64, usize)) -> String {
        let (from, to) = if from <= to { (from, to) } else { (to, from) };
        let mut out = String::new();
        for line in from.0..=to.0 {
            let Some(row) = self.line(line) else { continue };
            let start = if line == from.0 { from.1 } else { 0 };
            let end = if line == to.0 { (to.1 + 1).min(row.cells.len()) } else { row.cells.len() };
            let end = if row.wrapped && line != to.0 { end } else { end.min(row.text_len()) };
            for cell in row.cells.get(start..end).unwrap_or(&[]) {
                if cell.attrs & attrs::SPACER == 0 {
                    out.push(cell.ch);
                    out.push_str(row.marks(cell));
                }
            }
            if line != to.0 && !row.wrapped {
                out.push('\n');
            }
        }
        out
    }

    /// The word around column `col` of line `line` (for double-click): start and end column, both included.
    pub fn word_at(&self, line: u64, col: usize) -> Option<(usize, usize)> {
        let row = self.line(line)?;
        let is_word = |c: &Cell| !c.ch.is_whitespace() && !"\"'`()[]{}<>|;,".contains(c.ch);
        if !is_word(row.cells.get(col)?) {
            return None;
        }
        let start = row.cells[..col].iter().rposition(|c| !is_word(c)).map_or(0, |i| i + 1);
        let end = row.cells[col..].iter().position(|c| !is_word(c)).map_or(row.cells.len(), |i| col + i) - 1;
        Some((start, end))
    }

    /// Changes the size. The shell's screen is reflowed ([`reflow::reflow`]), the alternate screen only cut or padded.
    /// The scroll region is reset; the cursor stays on its line.
    pub fn resize(&mut self, cols: usize, lines: usize) {
        let (cols, lines) = (cols.max(2), lines.max(1));
        if cols == self.cols() && lines == self.lines() {
            return;
        }
        // The shell's screen: wrapped lines follow the new width. While a full-screen program runs, its cursor is
        // the one saved when the alternate screen was entered.
        let alt_on = self.modes.alt_screen;
        let primary_cursor = if alt_on { &mut self.saved[0].cursor } else { &mut self.cursor };
        let at = (primary_cursor.row.min(self.primary.rows.len() - 1), primary_cursor.col);
        (primary_cursor.row, primary_cursor.col) = reflow::reflow(&mut self.primary, cols, lines, at);
        primary_cursor.pending_wrap = false;
        self.alt.set_cols(cols);
        let shift = self.alt.set_lines(lines, self.cursor.row, false);
        if alt_on {
            self.cursor.row = (self.cursor.row as isize + shift).clamp(0, lines as isize - 1) as usize;
        }
        self.cursor.col = self.cursor.col.min(cols - 1);
        self.cursor.pending_wrap = false;
        for saved in &mut self.saved {
            saved.cursor.row = saved.cursor.row.min(lines - 1);
            saved.cursor.col = saved.cursor.col.min(cols - 1);
        }
        self.top = 0;
        self.bottom = lines;
        self.tabs = default_tabs(cols);
    }

    /// Drops the scrollback of the primary screen.
    pub fn clear_history(&mut self) {
        let grid = &mut self.primary;
        grid.dropped += grid.history.len() as u64;
        grid.history.clear();
    }

    /// Back to the initial state (RIS), keeping size and scrollback.
    pub(crate) fn reset(&mut self) {
        let (cols, lines) = (self.cols(), self.lines());
        let scrollback = self.primary.max_history;
        let history = std::mem::take(&mut self.primary.history);
        let dropped = self.primary.dropped;
        let stamp = self.next_stamp;
        *self = Term::new(cols, lines, scrollback);
        self.primary.history = history;
        self.primary.dropped = dropped;
        self.next_stamp = stamp;
    }
}

fn default_tabs(cols: usize) -> Vec<bool> {
    (0..cols).map(|c| c > 0 && c % 8 == 0).collect()
}
