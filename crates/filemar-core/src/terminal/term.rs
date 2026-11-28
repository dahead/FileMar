//! [`Term`], the terminal emulator's interface: bytes from a shell go in ([`Term::feed`]), rows of cells with
//! colors and attributes, a cursor and scrollback come out.

use super::cell::Cell;
use super::emulator::Emulator;
use super::host::Host;
use super::modes::{CursorShape, Modes};
use super::row::Row;
use super::screen::Screen;
use super::writer::Writer;

/// Lines kept in the scrollback of the primary screen.
pub const DEFAULT_SCROLLBACK: usize = 10_000;

pub struct Term {
    parser: vtparse::VTParser,
    screen: Screen,
    writer: Writer,
    host: Host,
}

impl Term {
    pub fn new(cols: usize, lines: usize, scrollback: usize) -> Term {
        let (cols, lines) = (cols.max(2), lines.max(1));
        Term {
            parser: vtparse::VTParser::new(),
            screen: Screen::new(cols, lines, scrollback),
            writer: Writer::new(),
            host: Host::default(),
        }
    }

    /// Processes output of the shell.
    pub fn feed(&mut self, bytes: &[u8]) {
        let mut emulator = Emulator::new(&mut self.screen, &mut self.writer, &mut self.host);
        self.parser.parse(bytes, &mut emulator);
    }

    pub fn cols(&self) -> usize {
        self.screen.cols()
    }

    pub fn lines(&self) -> usize {
        self.screen.lines()
    }

    pub fn modes(&self) -> &Modes {
        self.screen.modes()
    }

    /// Window title set by the program (OSC 0/2); empty if none.
    pub fn title(&self) -> &str {
        self.host.title()
    }

    /// Sets this computer's host names (from the platform): a folder report from any other host is ignored.
    pub fn set_local_hosts(&mut self, hosts: Vec<String>) {
        self.host.set_local_hosts(hosts);
    }

    /// Working folder last reported by the shell (OSC 7) for this computer, if it does.
    pub fn cwd(&self) -> Option<&str> {
        self.host.cwd()
    }

    /// Cursor row, column and shape.
    pub fn cursor(&self) -> (usize, usize, CursorShape) {
        let (row, col) = self.writer.position();
        (row, col.min(self.cols() - 1), self.writer.shape())
    }

    /// Replies to send to the shell (empty most of the time).
    pub fn take_responses(&mut self) -> Vec<u8> {
        self.host.take_responses()
    }

    /// Lines in the scrollback of the visible screen (none on the alternate screen).
    pub fn history_len(&self) -> usize {
        self.screen.history_len()
    }

    /// Visible row `row` with the view scrolled back by `scroll` lines.
    pub fn view_row(&self, scroll: usize, row: usize) -> &Row {
        self.screen.view_row(scroll, row)
    }

    /// Absolute line number of visible row `row` scrolled back by `scroll` (stable while output scrolls).
    pub fn view_line(&self, scroll: usize, row: usize) -> u64 {
        self.screen.view_line(scroll, row)
    }

    /// The row with absolute line number `abs`.
    pub fn line(&self, abs: u64) -> Option<&Row> {
        self.screen.line(abs)
    }

    /// Absolute line numbers that still exist: `first..end`.
    pub fn line_range(&self) -> (u64, u64) {
        self.screen.line_range()
    }

    /// Gives every dirty row among the visible ones a new stamp. Called by the UI before drawing.
    pub fn stamp_rows(&mut self, scroll: usize) {
        self.screen.stamp_rows(scroll);
    }

    /// Text between two cells (absolute line, column), both included; wrapped rows are joined without a break.
    pub fn text(&self, from: (u64, usize), to: (u64, usize)) -> String {
        let (from, to) = if from <= to { (from, to) } else { (to, from) };
        let mut out = String::new();
        for line in from.0..=to.0 {
            let Some(row) = self.line(line) else { continue };
            let cells = row.cells();
            let start = if line == from.0 { from.1 } else { 0 };
            let end = if line == to.0 { (to.1 + 1).min(cells.len()) } else { cells.len() };
            let end = if row.is_wrapped() && line != to.0 { end } else { end.min(row.text_len()) };
            for cell in cells.get(start..end).unwrap_or(&[]) {
                if cell.attrs & Cell::SPACER == 0 {
                    out.push(cell.ch);
                    out.push_str(row.marks(cell));
                }
            }
            if line != to.0 && !row.is_wrapped() {
                out.push('\n');
            }
        }
        out
    }

    /// The word around column `col` of line `line` (for double-click): start and end column, both included.
    pub fn word_at(&self, line: u64, col: usize) -> Option<(usize, usize)> {
        let cells = self.line(line)?.cells();
        let is_word = |c: &Cell| !c.ch.is_whitespace() && !"\"'`()[]{}<>|;,".contains(c.ch);
        if !is_word(cells.get(col)?) {
            return None;
        }
        let start = cells[..col].iter().rposition(|c| !is_word(c)).map_or(0, |i| i + 1);
        let end = cells[col..].iter().position(|c| !is_word(c)).map_or(cells.len(), |i| col + i) - 1;
        Some((start, end))
    }

    /// Changes the size. The shell's screen is reflowed, the alternate screen only cut or padded. The scroll region
    /// is reset; the cursor stays on its line.
    pub fn resize(&mut self, cols: usize, lines: usize) {
        let (cols, lines) = (cols.max(2), lines.max(1));
        if cols == self.cols() && lines == self.lines() {
            return;
        }
        self.writer.resize(&mut self.screen, cols, lines);
    }

    /// Drops the scrollback of the primary screen.
    pub fn clear_history(&mut self) {
        self.screen.clear_history();
    }
}
