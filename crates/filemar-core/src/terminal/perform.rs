//! Printing, C0/C1 controls, ESC and OSC sequences, and the cursor/scroll helpers the CSI handlers share.

use super::grid::{Cell, attrs};
use super::{CursorShape, Saved, Term};
use unicode_width::UnicodeWidthChar;
use vtparse::{CsiParam, VTActor};

/// The zero-width joiner of emoji sequences (👩‍💻 is 👩, ZWJ, 💻). Between letters (Devanagari, Arabic) it only
/// shapes them; they keep their own cells.
const ZWJ: char = '\u{200d}';

impl Term {
    /// An empty cell in the current background color.
    pub(crate) fn blank(&self) -> Cell {
        Cell::blank(self.cursor.pen.bg)
    }

    /// First and last row (exclusive) the cursor may reach: the scroll region in origin mode, else the screen.
    pub(crate) fn row_bounds(&self) -> (usize, usize) {
        if self.modes.origin { (self.top, self.bottom) } else { (0, self.lines()) }
    }

    /// Moves the cursor to `row`, `col` (absolute, clamped).
    pub(crate) fn goto(&mut self, row: usize, col: usize) {
        self.cursor.row = row.min(self.lines() - 1);
        self.cursor.col = col.min(self.cols() - 1);
        self.cursor.pending_wrap = false;
    }

    /// Cursor addressing (CUP, VPA): rows count from the scroll region's top in origin mode.
    pub(crate) fn goto_origin(&mut self, row: usize, col: usize) {
        let (top, bottom) = self.row_bounds();
        self.goto((top + row).min(bottom - 1), col);
    }

    /// Line feed: down one row, scrolling the region at its bottom edge.
    pub(crate) fn linefeed(&mut self) {
        self.cursor.pending_wrap = false;
        if self.cursor.row + 1 == self.bottom {
            self.scroll_up(1);
        } else if self.cursor.row + 1 < self.lines() {
            self.cursor.row += 1;
        }
    }

    /// Reverse index: up one row, scrolling the region down at its top edge.
    pub(crate) fn reverse_index(&mut self) {
        self.cursor.pending_wrap = false;
        if self.cursor.row == self.top {
            self.scroll_down(1);
        } else {
            self.cursor.row = self.cursor.row.saturating_sub(1);
        }
    }

    /// Scrolls the region up; lines leaving the top of a full-screen region go to the scrollback.
    pub(crate) fn scroll_up(&mut self, n: usize) {
        let (top, bottom, blank) = (self.top, self.bottom, self.blank());
        let keep = top == 0 && !self.modes.alt_screen;
        self.grid_mut().scroll_up(top, bottom, n, blank, keep);
    }

    pub(crate) fn scroll_down(&mut self, n: usize) {
        let (top, bottom, blank) = (self.top, self.bottom, self.blank());
        self.grid_mut().scroll_down(top, bottom, n, blank);
    }

    pub(crate) fn tab_forward(&mut self, n: usize) {
        let cols = self.cols();
        for _ in 0..n {
            let next = (self.cursor.col + 1..cols).find(|&c| self.tabs[c]).unwrap_or(cols - 1);
            self.cursor.col = next;
        }
        self.cursor.pending_wrap = false;
    }

    pub(crate) fn tab_backward(&mut self, n: usize) {
        for _ in 0..n {
            self.cursor.col = (0..self.cursor.col).rev().find(|&c| self.tabs[c]).unwrap_or(0);
        }
        self.cursor.pending_wrap = false;
    }

    pub(crate) fn save_cursor(&mut self) {
        let i = self.modes.alt_screen as usize;
        self.saved[i] = Saved { cursor: self.cursor, origin: self.modes.origin, charsets: self.charsets, gl: self.gl };
    }

    pub(crate) fn restore_cursor(&mut self) {
        let s = self.saved[self.modes.alt_screen as usize];
        self.cursor = s.cursor;
        self.cursor.row = self.cursor.row.min(self.lines() - 1);
        self.cursor.col = self.cursor.col.min(self.cols() - 1);
        self.modes.origin = s.origin;
        self.charsets = s.charsets;
        self.gl = s.gl;
    }

    /// Switches between the primary and the alternate screen (the alternate one starts empty).
    pub(crate) fn set_alt_screen(&mut self, on: bool, save: bool) {
        if on == self.modes.alt_screen {
            return;
        }
        if on && save {
            self.save_cursor();
        }
        self.modes.alt_screen = on;
        if on {
            let (blank, lines, cols) = (self.blank(), self.lines(), self.cols());
            for row in 0..lines {
                self.grid_mut().erase(row, 0, cols, blank);
            }
        } else if save {
            self.restore_cursor();
        }
        let grid = self.grid_mut();
        for row in &mut grid.rows {
            row.dirty = true;
        }
    }

    fn put_char(&mut self, c: char) {
        if std::mem::take(&mut self.joining) && self.join(c) {
            return;
        }
        let width = match c.width() {
            Some(0) => return self.combine(c),
            Some(w) => w,
            None => 1,
        };
        let cols = self.cols();
        if self.cursor.pending_wrap && self.modes.autowrap {
            let row = self.cursor.row;
            self.grid_mut().rows[row].wrapped = true;
            self.cursor.col = 0;
            self.linefeed();
        }
        if width == 2 && self.cursor.col + 1 >= cols {
            if !self.modes.autowrap {
                return;
            }
            let (row, col, blank) = (self.cursor.row, self.cursor.col, self.blank());
            self.grid_mut().erase(row, col, cols, blank);
            self.grid_mut().rows[row].wrapped = true;
            self.cursor.col = 0;
            self.linefeed();
        }
        let (row, col) = (self.cursor.row, self.cursor.col);
        let pen = self.cursor.pen;
        if self.modes.insert {
            let blank = self.blank();
            self.grid_mut().insert_cells(row, col, width, blank);
        }
        let grid = self.grid_mut();
        grid.split_wide(row, col);
        grid.split_wide(row, col + width);
        let r = &mut grid.rows[row];
        r.dirty = true;
        let wide = if width == 2 { attrs::WIDE } else { 0 };
        r.cells[col] = Cell { ch: c, fg: pen.fg, bg: pen.bg, attrs: pen.attrs | wide, marks: 0 };
        if width == 2 {
            r.cells[col + 1] = Cell { ch: ' ', fg: pen.fg, bg: pen.bg, attrs: pen.attrs | attrs::SPACER, marks: 0 };
        }
        self.last_char = c;
        if col + width >= cols {
            self.cursor.col = cols - 1;
            self.cursor.pending_wrap = self.modes.autowrap;
        } else {
            self.cursor.col = col + width;
        }
    }

    /// The cell the character before the cursor stands in (the first half of a double-width one): with a wrap
    /// pending the cursor still stands on the last character written.
    fn before_cursor(&self) -> Option<(usize, usize)> {
        let (row, col) = (self.cursor.row, self.cursor.col);
        let mut at = if self.cursor.pending_wrap { col } else { col.checked_sub(1)? };
        if at > 0 && self.grid().rows[row].cells[at].attrs & attrs::SPACER != 0 {
            at -= 1;
        }
        Some((row, at))
    }

    /// A zero-width character joins the character before the cursor: a combining mark (an accent written after its
    /// letter, as in decomposed names) becomes one precomposed character with it where one exists; any other is
    /// kept with the cell and drawn with it (marks without a precomposed form, joiners and variation selectors of
    /// emoji sequences). Nothing before the cursor: it is dropped.
    fn combine(&mut self, mark: char) {
        let Some((row, at)) = self.before_cursor() else { return };
        let r = &mut self.grid_mut().rows[row];
        r.dirty = true;
        if r.cells[at].marks == 0
            && let Some(c) = unicode_normalization::char::compose(r.cells[at].ch, mark)
        {
            r.cells[at].ch = c;
            self.last_char = c;
            return;
        }
        r.add_mark(at, mark);
        // A zero-width joiner after an emoji glues the next character (the next emoji of a sequence) to this cell.
        self.joining = mark == ZWJ && !r.cells[at].ch.is_alphanumeric();
    }

    /// The character after a zero-width joiner joins the cell the joiner was added to; false when the cursor no
    /// longer stands behind that cell, or for a letter or digit (only emoji join).
    fn join(&mut self, c: char) -> bool {
        if c.is_alphanumeric() {
            return false;
        }
        let Some((row, at)) = self.before_cursor() else { return false };
        let r = &mut self.grid_mut().rows[row];
        if !r.marks(&r.cells[at]).ends_with(ZWJ) {
            return false;
        }
        r.add_mark(at, c);
        r.dirty = true;
        true
    }

    fn esc(&mut self, intermediates: &[u8], byte: u8) {
        match (intermediates, byte) {
            ([], b'7') => self.save_cursor(),
            ([], b'8') => self.restore_cursor(),
            ([], b'D') => self.linefeed(),
            ([], b'E') => {
                self.cursor.col = 0;
                self.linefeed();
            }
            ([], b'H') => {
                let col = self.cursor.col;
                self.tabs[col] = true;
            }
            ([], b'M') => self.reverse_index(),
            ([], b'c') => self.reset(),
            ([], b'=') => self.modes.app_keypad = true,
            ([], b'>') => self.modes.app_keypad = false,
            ([b'('], set) => self.charsets[0] = set == b'0',
            ([b')'], set) => self.charsets[1] = set == b'0',
            ([b'#'], b'8') => {
                // DECALN: fill the screen with 'E' (alignment test).
                for row in &mut self.grid_mut().rows {
                    row.cells.fill(Cell { ch: 'E', ..Cell::BLANK });
                    row.dirty = true;
                }
                self.goto(0, 0);
            }
            _ => {}
        }
    }

    fn osc(&mut self, params: &[&[u8]]) {
        let Some(&code) = params.first() else { return };
        match code {
            b"0" | b"2" => {
                let title = params[1..].iter().map(|p| String::from_utf8_lossy(p)).collect::<Vec<_>>().join(";");
                self.title = title.chars().filter(|c| !c.is_control()).take(256).collect();
            }
            b"7" => {
                if let Some(path) = params.get(1).and_then(|url| file_url_path(url)) {
                    self.cwd = Some(path);
                }
            }
            _ => {}
        }
    }
}

/// The path of a `file://host/path` URL (OSC 7), percent-decoded.
fn file_url_path(url: &[u8]) -> Option<String> {
    let rest = url.strip_prefix(b"file://")?;
    let path = &rest[rest.iter().position(|&b| b == b'/')?..];
    let path = String::from_utf8(crate::launch::percent_decode(path)).ok()?;
    // Windows shells report `/C:/Users/…`.
    let windows = path.len() > 2 && path.as_bytes()[2] == b':';
    Some(if windows { path[1..].replace('/', "\\") } else { path })
}

/// DEC special graphics (line drawing) for `ESC ( 0`.
fn dec_graphics(c: char) -> char {
    match c {
        '`' => '◆',
        'a' => '▒',
        'f' => '°',
        'g' => '±',
        'j' => '┘',
        'k' => '┐',
        'l' => '┌',
        'm' => '└',
        'n' => '┼',
        'o' => '⎺',
        'p' => '⎻',
        'q' => '─',
        'r' => '⎼',
        's' => '⎽',
        't' => '├',
        'u' => '┤',
        'v' => '┴',
        'w' => '┬',
        'x' => '│',
        'y' => '≤',
        'z' => '≥',
        '{' => 'π',
        '|' => '≠',
        '}' => '£',
        '~' => '·',
        _ => c,
    }
}

impl VTActor for Term {
    fn print(&mut self, c: char) {
        let c = if self.charsets[self.gl] { dec_graphics(c) } else { c };
        self.put_char(c);
    }

    fn execute_c0_or_c1(&mut self, control: u8) {
        match control {
            0x07 => self.bell = true,
            0x08 => {
                self.cursor.col = self.cursor.col.saturating_sub(1);
                self.cursor.pending_wrap = false;
            }
            0x09 => self.tab_forward(1),
            0x0A..=0x0C => {
                if self.modes.newline {
                    self.cursor.col = 0;
                }
                self.linefeed();
            }
            0x0D => {
                self.cursor.col = 0;
                self.cursor.pending_wrap = false;
            }
            0x0E => self.gl = 1,
            0x0F => self.gl = 0,
            0x84 => self.linefeed(),
            0x85 => {
                self.cursor.col = 0;
                self.linefeed();
            }
            0x88 => {
                let col = self.cursor.col;
                self.tabs[col] = true;
            }
            0x8D => self.reverse_index(),
            _ => {}
        }
    }

    fn dcs_hook(&mut self, _mode: u8, _params: &[i64], _intermediates: &[u8], _ignored: bool) {}

    fn dcs_put(&mut self, _byte: u8) {}

    fn dcs_unhook(&mut self) {}

    fn esc_dispatch(&mut self, _params: &[i64], intermediates: &[u8], _ignored: bool, byte: u8) {
        self.esc(intermediates, byte);
    }

    fn csi_dispatch(&mut self, params: &[CsiParam], _truncated: bool, byte: u8) {
        self.csi(params, byte);
    }

    fn osc_dispatch(&mut self, params: &[&[u8]]) {
        self.osc(params);
    }

    fn apc_dispatch(&mut self, _data: Vec<u8>) {}
}

impl CursorShape {
    /// DECSCUSR parameter → shape (0–2 block, 3–4 underline, 5–6 bar).
    pub(crate) fn from_param(p: u16) -> CursorShape {
        match p {
            3 | 4 => CursorShape::Underline,
            5 | 6 => CursorShape::Bar,
            _ => CursorShape::Block,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Term;

    fn text(term: &Term, row: usize) -> String {
        let cols = term.cols() - 1;
        let line = term.view_line(0, row);
        term.text((line, 0), (line, cols))
    }

    #[test]
    fn a_decomposed_accent_joins_its_letter() {
        let mut term = Term::new(10, 2, 0);
        term.feed("Cafe\u{301} x".as_bytes());
        let row = term.view_row(0, 0);
        assert_eq!(row.cells[3].ch, 'é');
        assert_eq!(row.marks(&row.cells[3]), "");
        assert_eq!(text(&term, 0), "Café x");
    }

    #[test]
    fn marks_without_a_precomposed_form_stay_with_their_letter() {
        let mut term = Term::new(10, 2, 0);
        // q with a combining dot below and a combining arrow above: no single character stands for either.
        term.feed("q\u{323}\u{20d7}z".as_bytes());
        let row = term.view_row(0, 0);
        assert_eq!(row.marks(&row.cells[0]), "\u{323}\u{20d7}");
        assert_eq!(row.cells[1].ch, 'z');
        assert_eq!(text(&term, 0), "q\u{323}\u{20d7}z");
    }

    #[test]
    fn an_emoji_sequence_fills_one_double_cell() {
        let mut term = Term::new(10, 2, 0);
        let family = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}";
        term.feed(format!("{family}x\u{2764}\u{fe0f}").as_bytes());
        let row = term.view_row(0, 0);
        assert_eq!(row.cells[0].ch, '\u{1f468}');
        assert_eq!(row.marks(&row.cells[0]), "\u{200d}\u{1f469}\u{200d}\u{1f467}");
        assert_eq!(row.cells[2].ch, 'x');
        assert_eq!(row.marks(&row.cells[3]), "\u{fe0f}");
        assert_eq!(text(&term, 0), format!("{family}x\u{2764}\u{fe0f}"));
        let (_, col, _) = term.cursor();
        assert_eq!(col, 4);
    }

    #[test]
    fn a_joiner_between_letters_keeps_both_cells() {
        let mut term = Term::new(10, 2, 0);
        // Devanagari ka, virama, ZWJ, ssa: the ssa takes its own cell.
        term.feed("\u{915}\u{94d}\u{200d}\u{937}x".as_bytes());
        let row = term.view_row(0, 0);
        assert_eq!(row.cells[1].ch, '\u{937}');
        assert_eq!(row.cells[2].ch, 'x');
        // Arabic lam, ZWJ, alef.
        term.feed("\r\n\u{644}\u{200d}\u{627}".as_bytes());
        let row = term.view_row(0, 1);
        assert_eq!(row.cells[1].ch, '\u{627}');
        let (_, col, _) = term.cursor();
        assert_eq!(col, 2);
    }

    #[test]
    fn a_mark_at_the_wrap_point_joins_the_last_character() {
        let mut term = Term::new(3, 2, 0);
        term.feed("abq\u{323}".as_bytes());
        let row = term.view_row(0, 0);
        assert_eq!(row.marks(&row.cells[2]), "\u{323}");
    }

    #[test]
    fn an_overwritten_cell_loses_its_marks() {
        let mut term = Term::new(10, 2, 0);
        term.feed("q\u{323}\rx".as_bytes());
        let row = term.view_row(0, 0);
        assert_eq!(row.marks(&row.cells[0]), "");
        assert_eq!(text(&term, 0), "x");
    }
}
