//! One cell of the terminal's grid: a character with its colors and attribute flags, a plain value.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Color {
    #[default]
    Default,
    /// 0–15 the ANSI colors, 16–231 the color cube, 232–255 the gray ramp.
    Indexed(u8),
    Rgb(u8, u8, u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub fg: Color,
    pub bg: Color,
    /// Attribute flags ([`Cell::BOLD`] … [`Cell::SPACER`]).
    pub attrs: u16,
    /// Zero-width characters drawn with `ch` (combining marks, the rest of an emoji sequence): 0 for none, else
    /// the 1-based index into the row's marks ([`super::row::Row::marks`]). It fills the cell's padding: a cell stays
    /// 16 bytes.
    pub marks: u16,
}

impl Cell {
    pub const BOLD: u16 = 1;
    pub const DIM: u16 = 1 << 1;
    pub const ITALIC: u16 = 1 << 2;
    pub const UNDERLINE: u16 = 1 << 3;
    pub const BLINK: u16 = 1 << 4;
    pub const INVERSE: u16 = 1 << 5;
    pub const HIDDEN: u16 = 1 << 6;
    pub const STRIKE: u16 = 1 << 7;
    /// First half of a double-width character.
    pub const WIDE: u16 = 1 << 8;
    /// Second half of a double-width character (holds no character of its own).
    pub const SPACER: u16 = 1 << 9;

    pub(crate) const BLANK: Cell = Cell { ch: ' ', fg: Color::Default, bg: Color::Default, attrs: 0, marks: 0 };

    /// An empty cell with the background `bg` (erasing keeps the current background, like xterm).
    pub(crate) const fn blank(bg: Color) -> Cell {
        Cell { bg, ..Cell::BLANK }
    }
}

impl Default for Cell {
    fn default() -> Self {
        Cell::BLANK
    }
}
