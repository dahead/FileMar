//! The parameters of a CSI sequence, and SGR (colors and attributes of the pen).

use super::cell::{Attrs, Color};
use super::cursor::Pen;
use vtparse::CsiParam;

const MAX_PARAMS: usize = 32;

/// The marker before the parameters that makes a sequence a private one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Private {
    /// `?`
    Question,
    /// `>`
    Greater,
    /// `<`
    Less,
    /// `=`
    Equals,
}

impl Private {
    fn from_byte(byte: u8) -> Option<Private> {
        match byte {
            b'?' => Some(Private::Question),
            b'>' => Some(Private::Greater),
            b'<' => Some(Private::Less),
            b'=' => Some(Private::Equals),
            _ => None,
        }
    }
}

/// The intermediate byte after the parameters, which selects another function for the same final byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Intermediate {
    /// `SP`
    Space,
    /// `!`
    Bang,
    /// `$`
    Dollar,
    /// `"`
    Quote,
    /// Any other byte: a sequence the emulator does not know.
    Other,
}

impl Intermediate {
    fn from_byte(byte: u8) -> Intermediate {
        match byte {
            b' ' => Intermediate::Space,
            b'!' => Intermediate::Bang,
            b'$' => Intermediate::Dollar,
            b'"' => Intermediate::Quote,
            _ => Intermediate::Other,
        }
    }
}

/// CSI parameters in a fixed array. The protocol does not tell an omitted parameter from a zero one (both ask for
/// the function's default), so `vals[i]` is 0 for both; `sub` marks colon-separated sub-parameters.
pub(crate) struct Params {
    vals: [u16; MAX_PARAMS],
    sub: [bool; MAX_PARAMS],
    len: usize,
    private: Option<Private>,
    inter: Option<Intermediate>,
}

impl Params {
    pub(crate) fn parse(raw: &[CsiParam]) -> Params {
        let mut p = Params { vals: [0; MAX_PARAMS], sub: [false; MAX_PARAMS], len: 0, private: None, inter: None };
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
                CsiParam::P(c) => match Private::from_byte(c).filter(|_| !open) {
                    Some(private) => p.private = Some(private),
                    None => p.inter = Some(Intermediate::from_byte(c)),
                },
            }
        }
        if open {
            p.len = (p.len + 1).min(MAX_PARAMS);
        }
        p
    }

    /// The marker before the parameters, if the sequence is a private one.
    pub(crate) fn private(&self) -> Option<Private> {
        self.private
    }

    /// The intermediate byte after the parameters, if there is one.
    pub(crate) fn inter(&self) -> Option<Intermediate> {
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

    /// Parameter `i`; `None` when it is omitted or zero: the function's default is asked for.
    pub(crate) fn param(&self, i: usize) -> Option<u16> {
        self.values().get(i).copied().filter(|&v| v != 0)
    }

    /// Parameter `i` as a count (at least 1).
    pub(crate) fn n(&self, i: usize) -> usize {
        self.param(i).map_or(1, usize::from)
    }

    /// Parameter `i` as a number that may be zero (a color component), 0 when omitted.
    fn value(&self, i: usize) -> u16 {
        self.values().get(i).copied().unwrap_or(0)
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
        match v {
            0 => *pen = Pen::default(),
            1 => pen.attrs.insert(Attrs::BOLD),
            2 => pen.attrs.insert(Attrs::DIM),
            3 => pen.attrs.insert(Attrs::ITALIC),
            // `4:0` is "no underline".
            4 if i + 1 < p.len && p.sub[i + 1] && p.vals[i + 1] == 0 => pen.attrs.remove(Attrs::UNDERLINE),
            4 => pen.attrs.insert(Attrs::UNDERLINE),
            5 | 6 => pen.attrs.insert(Attrs::BLINK),
            7 => pen.attrs.insert(Attrs::INVERSE),
            8 => pen.attrs.insert(Attrs::HIDDEN),
            9 => pen.attrs.insert(Attrs::STRIKE),
            21 => pen.attrs.insert(Attrs::UNDERLINE),
            22 => pen.attrs.remove(Attrs::BOLD | Attrs::DIM),
            23 => pen.attrs.remove(Attrs::ITALIC),
            24 => pen.attrs.remove(Attrs::UNDERLINE),
            25 => pen.attrs.remove(Attrs::BLINK),
            27 => pen.attrs.remove(Attrs::INVERSE),
            28 => pen.attrs.remove(Attrs::HIDDEN),
            29 => pen.attrs.remove(Attrs::STRIKE),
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
        let at = |k: usize| p.value(i + 1 + k);
        let color = match (at(0), subs) {
            (5, 2..) => Some(Color::Indexed(byte(at(1)))),
            (2, 5..) => Some(Color::Rgb(byte(at(2)), byte(at(3)), byte(at(4)))),
            (2, 4) => Some(Color::Rgb(byte(at(1)), byte(at(2)), byte(at(3)))),
            _ => None,
        };
        return (color, 0);
    }
    match p.value(i + 1) {
        5 if i + 2 < p.len => (Some(Color::Indexed(byte(p.value(i + 2)))), 2),
        2 if i + 4 < p.len => (Some(Color::Rgb(byte(p.value(i + 2)), byte(p.value(i + 3)), byte(p.value(i + 4)))), 4),
        _ => (None, 1),
    }
}
