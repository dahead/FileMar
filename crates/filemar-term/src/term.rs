//! [`Term`], the terminal emulator's interface: bytes from a shell go in ([`Term::feed`]), rows of cells with
//! colors and attributes, a cursor and scrollback come out.

use super::cell::Cell;
use super::emulator::Emulator;
use super::host::Host;
use super::modes::Modes;
use super::pos::{CellPos, ColRange, CursorState, LineNo, LinePos};
use super::row::Row;
use super::screen::Screen;
use super::writer::Writer;
use std::ops::Range;
use std::path::Path;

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
    pub fn cwd(&self) -> Option<&Path> {
        self.host.cwd()
    }

    /// The cursor's cell and shape.
    pub fn cursor(&self) -> CursorState {
        let CellPos { row, col } = self.writer.position();
        CursorState { pos: CellPos { row, col: col.min(self.cols() - 1) }, shape: self.writer.shape() }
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

    /// Number of the line in visible row `row` scrolled back by `scroll` (stable while output scrolls).
    pub fn view_line(&self, scroll: usize, row: usize) -> LineNo {
        self.screen.view_line(scroll, row)
    }

    /// The row of line `line`, if it still exists.
    pub fn line(&self, line: LineNo) -> Option<&Row> {
        self.screen.line(line)
    }

    /// The numbers of the lines that still exist (scrollback and screen).
    pub fn line_range(&self) -> Range<LineNo> {
        self.screen.line_range()
    }

    /// Gives every dirty row among the visible ones a new stamp. Called by the UI before drawing.
    pub fn stamp_rows(&mut self, scroll: usize) {
        self.screen.stamp_rows(scroll);
    }

    /// Text between two cells, both included; wrapped rows are joined without a break.
    pub fn text(&self, from: LinePos, to: LinePos) -> String {
        let (from, to) = if from <= to { (from, to) } else { (to, from) };
        let mut out = String::new();
        for line in from.line.through(to.line) {
            let Some(row) = self.line(line) else { continue };
            let cells = row.cells();
            let start = if line == from.line { from.col } else { 0 };
            let end = if line == to.line { (to.col + 1).min(cells.len()) } else { cells.len() };
            let end = if row.is_wrapped() && line != to.line { end } else { end.min(row.text_len()) };
            for cell in cells.get(start..end).unwrap_or(&[]).iter().filter(|cell| !cell.is_tail()) {
                out.push(cell.ch);
                out.push_str(row.marks(cell).unwrap_or_default());
            }
            if line != to.line && !row.is_wrapped() {
                out.push('\n');
            }
        }
        out
    }

    /// The columns of the word around the cell `at` (for double-click); `None` when no word is there.
    pub fn word_at(&self, at: LinePos) -> Option<ColRange> {
        let cells = self.line(at.line)?.cells();
        let is_word = |c: &Cell| !c.ch.is_whitespace() && !"\"'`()[]{}<>|;,".contains(c.ch);
        if !is_word(cells.get(at.col)?) {
            return None;
        }
        let first = cells[..at.col].iter().rposition(|c| !is_word(c)).map_or(0, |i| i + 1);
        let last = cells[at.col..].iter().position(|c| !is_word(c)).map_or(cells.len(), |i| at.col + i) - 1;
        Some(ColRange { first, last })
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
