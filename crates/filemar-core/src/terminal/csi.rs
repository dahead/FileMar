//! CSI sequences: cursor movement, erasing, inserting/deleting, scrolling, modes, colors (SGR) and reports.

use super::grid::{Color, attrs};
use super::{CursorShape, MouseMode, Pen, Term};
use std::io::Write;
use vtparse::CsiParam;

const MAX_PARAMS: usize = 32;

/// CSI parameters in a fixed array: `vals[i]` is 0 when omitted; `sub` marks colon-separated sub-parameters.
struct Params {
    vals: [u16; MAX_PARAMS],
    sub: [bool; MAX_PARAMS],
    len: usize,
    /// `?`, `>`, `<` or `=` before the parameters.
    private: u8,
    /// Intermediate byte after the parameters (`SP`, `!`, `$`, `"`).
    inter: u8,
}

impl Params {
    fn parse(raw: &[CsiParam]) -> Params {
        let mut p = Params { vals: [0; MAX_PARAMS], sub: [false; MAX_PARAMS], len: 0, private: 0, inter: 0 };
        let mut open = false;
        for item in raw {
            match *item {
                CsiParam::Integer(v) => {
                    if p.len < MAX_PARAMS {
                        p.vals[p.len] = v.clamp(0, u16::MAX as i64) as u16;
                    }
                    open = true;
                }
                CsiParam::P(sep @ (b';' | b':')) => {
                    p.len = (p.len + 1).min(MAX_PARAMS - 1);
                    p.sub[p.len] = sep == b':';
                    open = true;
                }
                CsiParam::P(c @ (b'?' | b'>' | b'<' | b'=')) if !open => p.private = c,
                CsiParam::P(c) => p.inter = c,
            }
        }
        if open {
            p.len = (p.len + 1).min(MAX_PARAMS);
        }
        p
    }

    /// Parameter `i`, with `default` for omitted or zero values.
    fn get(&self, i: usize, default: u16) -> u16 {
        match self.vals.get(i).copied() {
            Some(0) | None => default,
            Some(v) if i < self.len => v,
            Some(_) => default,
        }
    }

    /// Parameter `i` as a count (at least 1).
    fn n(&self, i: usize) -> usize {
        self.get(i, 1) as usize
    }

    /// Parameter `i` as given (0 when omitted).
    fn raw(&self, i: usize) -> u16 {
        if i < self.len { self.vals[i] } else { 0 }
    }
}

impl Term {
    pub(crate) fn csi(&mut self, raw: &[CsiParam], byte: u8) {
        let p = Params::parse(raw);
        let (row, col) = (self.cursor.row, self.cursor.col);
        let (cols, lines) = (self.cols(), self.lines());
        match (p.private, p.inter, byte) {
            (0, 0, b'@') => {
                let blank = self.blank();
                self.grid_mut().insert_cells(row, col, p.n(0), blank);
            }
            (0, 0, b'A') => {
                let top = if row >= self.top { self.top } else { 0 };
                self.goto(row.saturating_sub(p.n(0)).max(top), col);
            }
            (0, 0, b'B' | b'e') => {
                let bottom = if row < self.bottom { self.bottom } else { lines };
                self.goto((row + p.n(0)).min(bottom - 1), col);
            }
            (0, 0, b'C' | b'a') => self.goto(row, col + p.n(0)),
            (0, 0, b'D') => self.goto(row, col.saturating_sub(p.n(0))),
            (0, 0, b'E') => self.goto((row + p.n(0)).min(self.bottom.max(row + 1) - 1), 0),
            (0, 0, b'F') => self.goto(row.saturating_sub(p.n(0)).max(self.top.min(row)), 0),
            (0, 0, b'G' | b'`') => self.goto(row, p.n(0) - 1),
            (0, 0, b'H' | b'f') => self.goto_origin(p.n(0) - 1, p.n(1) - 1),
            (0, 0, b'I') => self.tab_forward(p.n(0)),
            (0 | b'?', 0, b'J') => self.erase_display(p.raw(0)),
            (0 | b'?', 0, b'K') => self.erase_line(p.raw(0)),
            (0, 0, b'L') => self.insert_lines(p.n(0)),
            (0, 0, b'M') => self.delete_lines(p.n(0)),
            (0, 0, b'P') => {
                let blank = self.blank();
                self.grid_mut().delete_cells(row, col, p.n(0), blank);
            }
            (0, 0, b'S') => self.scroll_up(p.n(0)),
            (0, 0, b'T') if p.len <= 1 => self.scroll_down(p.n(0)),
            (0, 0, b'X') => {
                let blank = self.blank();
                self.grid_mut().erase(row, col, col + p.n(0), blank);
                self.cursor.pending_wrap = false;
            }
            (0, 0, b'Z') => self.tab_backward(p.n(0)),
            (0, 0, b'b') => {
                let c = self.last_char;
                for _ in 0..p.n(0).min(cols * lines) {
                    vtparse::VTActor::print(self, c);
                }
            }
            (0, 0, b'c') => self.responses.extend_from_slice(b"\x1b[?62;22c"),
            (b'>', 0, b'c') => self.responses.extend_from_slice(b"\x1b[>0;10;1c"),
            (0, 0, b'd') => self.goto_origin(p.n(0) - 1, col),
            (0, 0, b'g') => match p.raw(0) {
                0 => self.tabs[col] = false,
                3 => self.tabs.fill(false),
                _ => {}
            },
            (priv_, 0, b'h' | b'l') => {
                for i in 0..p.len {
                    self.set_mode(priv_ == b'?', p.vals[i], byte == b'h');
                }
            }
            (0, 0, b'm') => self.sgr(&p),
            (0, 0, b'n') => self.report(p.raw(0)),
            (0, b' ', b'q') => self.cursor_shape = CursorShape::from_param(p.raw(0)),
            (0, b'!', b'p') => self.soft_reset(),
            (0, 0, b'r') => {
                let top = p.n(0) - 1;
                let bottom = (p.get(1, lines as u16) as usize).min(lines);
                if top + 1 < bottom {
                    self.top = top;
                    self.bottom = bottom;
                    self.goto_origin(0, 0);
                }
            }
            (0, 0, b's') => self.save_cursor(),
            (0, 0, b'u') => self.restore_cursor(),
            (0, 0, b't') if p.raw(0) == 18 => {
                let _ = write!(self.responses, "\x1b[8;{lines};{cols}t");
            }
            _ => {}
        }
    }

    fn erase_display(&mut self, mode: u16) {
        let (row, col, cols, lines, blank) =
            (self.cursor.row, self.cursor.col, self.cols(), self.lines(), self.blank());
        let grid = self.grid_mut();
        match mode {
            0 => {
                grid.erase(row, col, cols, blank);
                (row + 1..lines).for_each(|r| grid.erase(r, 0, cols, blank));
            }
            1 => {
                (0..row).for_each(|r| grid.erase(r, 0, cols, blank));
                grid.erase(row, 0, col + 1, blank);
            }
            2 => (0..lines).for_each(|r| grid.erase(r, 0, cols, blank)),
            3 => self.clear_history(),
            _ => {}
        }
        self.cursor.pending_wrap = false;
    }

    fn erase_line(&mut self, mode: u16) {
        let (row, col, cols, blank) = (self.cursor.row, self.cursor.col, self.cols(), self.blank());
        let grid = self.grid_mut();
        match mode {
            0 => grid.erase(row, col, cols, blank),
            1 => grid.erase(row, 0, col + 1, blank),
            2 => grid.erase(row, 0, cols, blank),
            _ => {}
        }
        self.cursor.pending_wrap = false;
    }

    fn insert_lines(&mut self, n: usize) {
        let (row, top, bottom, blank) = (self.cursor.row, self.top, self.bottom, self.blank());
        if row < top || row >= bottom {
            return;
        }
        self.grid_mut().scroll_down(row, bottom, n, blank);
        self.cursor.col = 0;
        self.cursor.pending_wrap = false;
    }

    fn delete_lines(&mut self, n: usize) {
        let (row, top, bottom, blank) = (self.cursor.row, self.top, self.bottom, self.blank());
        if row < top || row >= bottom {
            return;
        }
        self.grid_mut().scroll_up(row, bottom, n, blank, false);
        self.cursor.col = 0;
        self.cursor.pending_wrap = false;
    }

    fn set_mode(&mut self, private: bool, mode: u16, on: bool) {
        let m = &mut self.modes;
        match (private, mode) {
            (false, 4) => m.insert = on,
            (false, 20) => m.newline = on,
            (true, 1) => m.app_cursor = on,
            (true, 6) => {
                m.origin = on;
                self.goto_origin(0, 0);
            }
            (true, 7) => m.autowrap = on,
            (true, 25) => m.cursor_visible = on,
            (true, 47 | 1047) => self.set_alt_screen(on, false),
            (true, 1048) => {
                if on {
                    self.save_cursor();
                } else {
                    self.restore_cursor();
                }
            }
            (true, 1049) => self.set_alt_screen(on, true),
            (true, 1000) => m.mouse = if on { MouseMode::Click } else { MouseMode::Off },
            (true, 1002) => m.mouse = if on { MouseMode::Drag } else { MouseMode::Off },
            (true, 1003) => m.mouse = if on { MouseMode::Motion } else { MouseMode::Off },
            (true, 1004) => m.focus_events = on,
            (true, 1006) => m.sgr_mouse = on,
            (true, 2004) => m.bracketed_paste = on,
            _ => {}
        }
    }

    fn report(&mut self, what: u16) {
        match what {
            5 => self.responses.extend_from_slice(b"\x1b[0n"),
            6 => {
                let top = if self.modes.origin { self.top } else { 0 };
                let (row, col) = (self.cursor.row - top.min(self.cursor.row) + 1, self.cursor.col + 1);
                let _ = write!(self.responses, "\x1b[{row};{col}R");
            }
            _ => {}
        }
    }

    /// DECSTR: modes, pen, scroll region and saved cursor back to their defaults; the screen stays.
    fn soft_reset(&mut self) {
        let alt = self.modes.alt_screen;
        self.modes = super::Modes { alt_screen: alt, ..Default::default() };
        self.cursor.pen = Pen::default();
        self.cursor.pending_wrap = false;
        self.top = 0;
        self.bottom = self.lines();
        self.charsets = [false; 2];
        self.gl = 0;
        self.saved = Default::default();
    }

    fn sgr(&mut self, p: &Params) {
        if p.len == 0 {
            self.cursor.pen = Pen::default();
            return;
        }
        let pen = &mut self.cursor.pen;
        let mut i = 0;
        while i < p.len {
            let v = p.vals[i];
            let mut set = |flag: u16, on: bool| {
                if on {
                    pen.attrs |= flag;
                } else {
                    pen.attrs &= !flag;
                }
            };
            match v {
                0 => *pen = Pen::default(),
                1 => set(attrs::BOLD, true),
                2 => set(attrs::DIM, true),
                3 => set(attrs::ITALIC, true),
                4 => set(attrs::UNDERLINE, !(i + 1 < p.len && p.sub[i + 1] && p.vals[i + 1] == 0)),
                5 | 6 => set(attrs::BLINK, true),
                7 => set(attrs::INVERSE, true),
                8 => set(attrs::HIDDEN, true),
                9 => set(attrs::STRIKE, true),
                21 => set(attrs::UNDERLINE, true),
                22 => set(attrs::BOLD | attrs::DIM, false),
                23 => set(attrs::ITALIC, false),
                24 => set(attrs::UNDERLINE, false),
                25 => set(attrs::BLINK, false),
                27 => set(attrs::INVERSE, false),
                28 => set(attrs::HIDDEN, false),
                29 => set(attrs::STRIKE, false),
                30..=37 => pen.fg = Color::Indexed((v - 30) as u8),
                39 => pen.fg = Color::Default,
                40..=47 => pen.bg = Color::Indexed((v - 40) as u8),
                49 => pen.bg = Color::Default,
                90..=97 => pen.fg = Color::Indexed((v - 90 + 8) as u8),
                100..=107 => pen.bg = Color::Indexed((v - 100 + 8) as u8),
                38 | 48 | 58 => {
                    let (color, used) = extended_color(p, i);
                    match (v, color) {
                        (38, Some(c)) => pen.fg = c,
                        (48, Some(c)) => pen.bg = c,
                        _ => {} // 58: underline color, not drawn
                    }
                    i += used;
                }
                _ => {}
            }
            // Sub-parameters of a parameter belong to it (e.g. `4:3` curly underline).
            i += 1;
            while i < p.len && p.sub[i] {
                i += 1;
            }
        }
    }
}

/// Reads an extended color starting at parameter `i` (`38;5;n`, `38;2;r;g;b`, `38:5:n`, `38:2::r:g:b`). Returns
/// the color and how many `;`-separated parameters it used beyond `i` (colon forms use none).
fn extended_color(p: &Params, i: usize) -> (Option<Color>, usize) {
    let byte = |v: u16| v.min(255) as u8;
    if i + 1 < p.len && p.sub[i + 1] {
        let subs = (i + 1..p.len).take_while(|&j| p.sub[j]).count();
        let at = |k: usize| p.raw(i + 1 + k);
        let color = match (at(0), subs) {
            (5, 2..) => Some(Color::Indexed(byte(at(1)))),
            (2, 5..) => Some(Color::Rgb(byte(at(2)), byte(at(3)), byte(at(4)))),
            (2, 4) => Some(Color::Rgb(byte(at(1)), byte(at(2)), byte(at(3)))),
            _ => None,
        };
        return (color, 0);
    }
    match p.raw(i + 1) {
        5 if i + 2 < p.len => (Some(Color::Indexed(byte(p.raw(i + 2)))), 2),
        2 if i + 4 < p.len => (Some(Color::Rgb(byte(p.raw(i + 2)), byte(p.raw(i + 3)), byte(p.raw(i + 4)))), 4),
        _ => (None, 1),
    }
}
