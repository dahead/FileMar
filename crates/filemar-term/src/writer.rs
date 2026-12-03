//! The cursor and what it writes with: position, pen, the saved cursors (DECSC), the character sets, and how
//! printed characters land on the screen (wide characters, combining marks, emoji sequences, delayed wrap).

use super::cell::Cell;
use super::cursor::{Cursor, Pen, Saved};
use super::modes::{CursorShape, ScreenKind};
use super::screen::Screen;
use unicode_width::UnicodeWidthChar;

/// The zero-width joiner of emoji sequences (👩‍💻 is 👩, ZWJ, 💻). Between letters (Devanagari, Arabic) it only
/// shapes them; they keep their own cells.
const ZWJ: char = '\u{200d}';

/// Whether switching screens saves and restores the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SaveCursor {
    Yes,
    No,
}

/// DECSC's saved cursor of each screen.
#[derive(Clone, Copy, Debug, Default)]
struct SavedPerScreen {
    primary: Saved,
    alternate: Saved,
}

impl SavedPerScreen {
    fn of(&mut self, screen: ScreenKind) -> &mut Saved {
        match screen {
            ScreenKind::Primary => &mut self.primary,
            ScreenKind::Alternate => &mut self.alternate,
        }
    }
}

pub(crate) struct Writer {
    cursor: Cursor,
    /// DECSC's saved cursor, one per screen.
    saved: SavedPerScreen,
    /// G0/G1 use the DEC line drawing set; `gl` is the active one (SI/SO).
    charsets: [bool; 2],
    gl: usize,
    last_char: char,
    /// A zero-width joiner was just added to a cell: the next character joins that cell too.
    joining: bool,
    shape: CursorShape,
}

impl Writer {
    pub(crate) fn new() -> Writer {
        Writer {
            cursor: Cursor::default(),
            saved: Default::default(),
            charsets: [false; 2],
            gl: 0,
            last_char: ' ',
            joining: false,
            shape: CursorShape::Block,
        }
    }

    /// Cursor row and column.
    pub(crate) fn position(&self) -> (usize, usize) {
        (self.cursor.row, self.cursor.col)
    }

    pub(crate) fn shape(&self) -> CursorShape {
        self.shape
    }

    pub(crate) fn set_shape(&mut self, shape: CursorShape) {
        self.shape = shape;
    }

    /// The last character printed (for REP).
    pub(crate) fn last_char(&self) -> char {
        self.last_char
    }

    pub(crate) fn pen_mut(&mut self) -> &mut Pen {
        &mut self.cursor.pen
    }

    /// An empty cell in the current background color.
    pub(crate) fn blank(&self) -> Cell {
        Cell::blank(self.cursor.pen.bg)
    }

    /// The next character does not wrap first.
    pub(crate) fn clear_wrap(&mut self) {
        self.cursor.pending_wrap = false;
    }

    pub(crate) fn carriage_return(&mut self) {
        self.cursor.col = 0;
        self.cursor.pending_wrap = false;
    }

    pub(crate) fn backspace(&mut self) {
        self.cursor.col = self.cursor.col.saturating_sub(1);
        self.cursor.pending_wrap = false;
    }

    /// Selects G0 or G1 (SI/SO).
    pub(crate) fn shift(&mut self, gl: usize) {
        self.gl = gl;
    }

    /// G0 or G1 uses the DEC line drawing set (`dec`) or ASCII.
    pub(crate) fn designate(&mut self, set: usize, dec: bool) {
        self.charsets[set] = dec;
    }

    /// Moves the cursor to `row`, `col` (absolute, clamped).
    pub(crate) fn goto(&mut self, screen: &Screen, row: usize, col: usize) {
        self.cursor.row = row.min(screen.lines() - 1);
        self.cursor.col = col.min(screen.cols() - 1);
        self.cursor.pending_wrap = false;
    }

    /// Cursor addressing (CUP, VPA): rows count from the scroll region's top in origin mode.
    pub(crate) fn goto_origin(&mut self, screen: &Screen, row: usize, col: usize) {
        let (top, bottom) = screen.row_bounds();
        self.goto(screen, (top + row).min(bottom - 1), col);
    }

    /// Line feed: down one row, scrolling the region at its bottom edge.
    pub(crate) fn linefeed(&mut self, screen: &mut Screen) {
        self.cursor.pending_wrap = false;
        if self.cursor.row + 1 == screen.region().1 {
            screen.scroll_up(1, self.blank());
        } else if self.cursor.row + 1 < screen.lines() {
            self.cursor.row += 1;
        }
    }

    /// Reverse index: up one row, scrolling the region down at its top edge.
    pub(crate) fn reverse_index(&mut self, screen: &mut Screen) {
        self.cursor.pending_wrap = false;
        if self.cursor.row == screen.region().0 {
            screen.scroll_down(1, self.blank());
        } else {
            self.cursor.row = self.cursor.row.saturating_sub(1);
        }
    }

    pub(crate) fn tab_forward(&mut self, screen: &Screen, n: usize) {
        for _ in 0..n {
            self.cursor.col = screen.next_tab(self.cursor.col);
        }
        self.cursor.pending_wrap = false;
    }

    pub(crate) fn tab_backward(&mut self, screen: &Screen, n: usize) {
        for _ in 0..n {
            self.cursor.col = screen.prev_tab(self.cursor.col);
        }
        self.cursor.pending_wrap = false;
    }

    pub(crate) fn save(&mut self, screen: &Screen) {
        let modes = screen.modes();
        *self.saved.of(modes.screen) =
            Saved { cursor: self.cursor, origin: modes.origin, charsets: self.charsets, gl: self.gl };
    }

    pub(crate) fn restore(&mut self, screen: &mut Screen) {
        let s = *self.saved.of(screen.modes().screen);
        self.cursor = s.cursor;
        self.cursor.row = self.cursor.row.min(screen.lines() - 1);
        self.cursor.col = self.cursor.col.min(screen.cols() - 1);
        screen.modes_mut().origin = s.origin;
        self.charsets = s.charsets;
        self.gl = s.gl;
    }

    /// Shows screen `to` (the alternate one starts empty); with [`SaveCursor::Yes`] the cursor is saved on the way
    /// to the alternate screen and restored on the way back (1049).
    pub(crate) fn switch_screen(&mut self, screen: &mut Screen, to: ScreenKind, save: SaveCursor) {
        if to == screen.modes().screen {
            return;
        }
        if (to, save) == (ScreenKind::Alternate, SaveCursor::Yes) {
            self.save(screen);
        }
        screen.switch(to, self.blank());
        if (to, save) == (ScreenKind::Primary, SaveCursor::Yes) {
            self.restore(screen);
        }
    }

    /// DECSTR's part of the cursor: pen, delayed wrap, character sets and saved cursors back to their defaults.
    pub(crate) fn soft_reset(&mut self) {
        self.cursor.pen = Pen::default();
        self.cursor.pending_wrap = false;
        self.charsets = [false; 2];
        self.gl = 0;
        self.saved = Default::default();
    }

    /// Changes the size: the shell's screen is reflowed, the alternate screen only cut or padded; the cursor stays
    /// on its line. While a full-screen program runs, the shell's cursor is the one saved when the alternate screen
    /// was entered.
    pub(crate) fn resize(&mut self, screen: &mut Screen, cols: usize, lines: usize) {
        let shown = screen.modes().screen;
        let primary = match shown {
            ScreenKind::Primary => &mut self.cursor,
            ScreenKind::Alternate => &mut self.saved.of(ScreenKind::Primary).cursor,
        };
        (primary.row, primary.col) = screen.reflow_primary(cols, lines, (primary.row, primary.col));
        primary.pending_wrap = false;
        let shift = screen.fit_alt(cols, lines, self.cursor.row);
        match shown {
            ScreenKind::Primary => {}
            ScreenKind::Alternate => {
                self.cursor.row = (self.cursor.row as isize + shift).clamp(0, lines as isize - 1) as usize;
            }
        }
        self.cursor.col = self.cursor.col.min(cols - 1);
        self.cursor.pending_wrap = false;
        for saved in [&mut self.saved.primary, &mut self.saved.alternate] {
            saved.cursor.row = saved.cursor.row.min(lines - 1);
            saved.cursor.col = saved.cursor.col.min(cols - 1);
        }
    }

    /// Prints `c` in the current character set.
    pub(crate) fn print(&mut self, screen: &mut Screen, c: char) {
        let c = if self.charsets[self.gl] { dec_graphics(c) } else { c };
        self.put_char(screen, c);
    }

    fn put_char(&mut self, screen: &mut Screen, c: char) {
        if std::mem::take(&mut self.joining) && self.join(screen, c) {
            return;
        }
        let width = match c.width() {
            Some(0) => return self.combine(screen, c),
            Some(w) => w,
            None => 1,
        };
        let cols = screen.cols();
        let modes = *screen.modes();
        if self.cursor.pending_wrap && modes.autowrap {
            let row = self.cursor.row;
            screen.grid_mut().row_mut(row).set_wrapped(true);
            self.cursor.col = 0;
            self.linefeed(screen);
        }
        if width == 2 && self.cursor.col + 1 >= cols {
            if !modes.autowrap {
                return;
            }
            let (row, col, blank) = (self.cursor.row, self.cursor.col, self.blank());
            screen.grid_mut().erase(row, col, cols, blank);
            screen.grid_mut().row_mut(row).set_wrapped(true);
            self.cursor.col = 0;
            self.linefeed(screen);
        }
        let (row, col) = (self.cursor.row, self.cursor.col);
        let pen = self.cursor.pen;
        if modes.insert {
            let blank = self.blank();
            screen.grid_mut().insert_cells(row, col, width, blank);
        }
        let grid = screen.grid_mut();
        grid.split_wide(row, col);
        grid.split_wide(row, col + width);
        let r = grid.row_mut(row);
        r.touch();
        let wide = if width == 2 { Cell::WIDE } else { 0 };
        let cells = r.cells_mut();
        cells[col] = Cell { ch: c, fg: pen.fg, bg: pen.bg, attrs: pen.attrs | wide, marks: 0 };
        if width == 2 {
            cells[col + 1] = Cell { ch: ' ', fg: pen.fg, bg: pen.bg, attrs: pen.attrs | Cell::SPACER, marks: 0 };
        }
        self.last_char = c;
        if col + width >= cols {
            self.cursor.col = cols - 1;
            self.cursor.pending_wrap = modes.autowrap;
        } else {
            self.cursor.col = col + width;
        }
    }

    /// The cell the character before the cursor stands in (the first half of a double-width one): with a wrap
    /// pending the cursor still stands on the last character written.
    fn before_cursor(&self, screen: &Screen) -> Option<(usize, usize)> {
        let (row, col) = (self.cursor.row, self.cursor.col);
        let mut at = if self.cursor.pending_wrap { col } else { col.checked_sub(1)? };
        if at > 0 && screen.grid().row(row).cells()[at].attrs & Cell::SPACER != 0 {
            at -= 1;
        }
        Some((row, at))
    }

    /// A zero-width character joins the character before the cursor: a combining mark (an accent written after its
    /// letter, as in decomposed names) becomes one precomposed character with it where one exists; any other is
    /// kept with the cell and drawn with it (marks without a precomposed form, joiners and variation selectors of
    /// emoji sequences). Nothing before the cursor: it is dropped.
    fn combine(&mut self, screen: &mut Screen, mark: char) {
        let Some((row, at)) = self.before_cursor(screen) else { return };
        let r = screen.grid_mut().row_mut(row);
        r.touch();
        let cell = r.cells()[at];
        if cell.marks == 0
            && let Some(c) = unicode_normalization::char::compose(cell.ch, mark)
        {
            r.cells_mut()[at].ch = c;
            self.last_char = c;
            return;
        }
        r.add_mark(at, mark);
        // A zero-width joiner after an emoji glues the next character (the next emoji of a sequence) to this cell.
        self.joining = mark == ZWJ && !r.cells()[at].ch.is_alphanumeric();
    }

    /// The character after a zero-width joiner joins the cell the joiner was added to; false when the cursor no
    /// longer stands behind that cell, or for a letter or digit (only emoji join).
    fn join(&mut self, screen: &mut Screen, c: char) -> bool {
        if c.is_alphanumeric() {
            return false;
        }
        let Some((row, at)) = self.before_cursor(screen) else { return false };
        let r = screen.grid_mut().row_mut(row);
        if !r.marks(&r.cells()[at]).ends_with(ZWJ) {
            return false;
        }
        r.add_mark(at, c);
        r.touch();
        true
    }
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
