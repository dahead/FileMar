//! The parameters of a CSI sequence, and SGR (colors and attributes of the pen).

use super::cell::{Cell, Color};
use super::cursor::Pen;
use vtparse::CsiParam;

const MAX_PARAMS: usize = 32;

/// CSI parameters in a fixed array: `vals[i]` is 0 when omitted; `sub` marks colon-separated sub-parameters.
pub(crate) struct Params {
    vals: [u16; MAX_PARAMS],
    sub: [bool; MAX_PARAMS],
    len: usize,
    /// `?`, `>`, `<` or `=` before the parameters.
    private: u8,
    /// Intermediate byte after the parameters (`SP`, `!`, `$`, `"`).
    inter: u8,
}

impl Params {
    pub(crate) fn parse(raw: &[CsiParam]) -> Params {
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

    /// `?`, `>`, `<` or `=` before the parameters (0: none).
    pub(crate) fn private(&self) -> u8 {
        self.private
    }

    /// Intermediate byte after the parameters (0: none).
    pub(crate) fn inter(&self) -> u8 {
        self.inter
    }

    /// Number of parameters.
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    /// The parameters as given (0 when omitted).
    pub(crate) fn values(&self) -> &[u16] {
        &self.vals[..self.len]
    }

    /// Parameter `i`, with `default` for omitted or zero values.
    pub(crate) fn get(&self, i: usize, default: u16) -> u16 {
        match self.vals.get(i).copied() {
            Some(0) | None => default,
            Some(v) if i < self.len => v,
            Some(_) => default,
        }
    }

    /// Parameter `i` as a count (at least 1).
    pub(crate) fn n(&self, i: usize) -> usize {
        self.get(i, 1) as usize
    }

    /// Parameter `i` as given (0 when omitted).
    pub(crate) fn raw(&self, i: usize) -> u16 {
        if i < self.len { self.vals[i] } else { 0 }
    }
}

/// SGR: sets the pen's colors and attributes.
pub(crate) fn sgr(pen: &mut Pen, p: &Params) {
    if p.len == 0 {
        *pen = Pen::default();
        return;
    }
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
            1 => set(Cell::BOLD, true),
            2 => set(Cell::DIM, true),
            3 => set(Cell::ITALIC, true),
            4 => set(Cell::UNDERLINE, !(i + 1 < p.len && p.sub[i + 1] && p.vals[i + 1] == 0)),
            5 | 6 => set(Cell::BLINK, true),
            7 => set(Cell::INVERSE, true),
            8 => set(Cell::HIDDEN, true),
            9 => set(Cell::STRIKE, true),
            21 => set(Cell::UNDERLINE, true),
            22 => set(Cell::BOLD | Cell::DIM, false),
            23 => set(Cell::ITALIC, false),
            24 => set(Cell::UNDERLINE, false),
            25 => set(Cell::BLINK, false),
            27 => set(Cell::INVERSE, false),
            28 => set(Cell::HIDDEN, false),
            29 => set(Cell::STRIKE, false),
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
