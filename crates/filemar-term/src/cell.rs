//! One cell of the terminal's grid: a character with its colors, its style and its part in a double-width
//! character, a plain value.

use super::marks::MarkRef;
use std::ops::BitOr;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Color {
    #[default]
    Default,
    /// 0–15 the ANSI colors, 16–231 the color cube, 232–255 the gray ramp.
    Indexed(u8),
    Rgb(u8, u8, u8),
}

/// The style flags of a cell (set by SGR): a set of [`Attrs::BOLD`] … [`Attrs::STRIKE`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Attrs(u8);

impl Attrs {
    pub const NONE: Attrs = Attrs(0);
    pub const BOLD: Attrs = Attrs(1);
    pub const DIM: Attrs = Attrs(1 << 1);
    pub const ITALIC: Attrs = Attrs(1 << 2);
    pub const UNDERLINE: Attrs = Attrs(1 << 3);
    pub const BLINK: Attrs = Attrs(1 << 4);
    pub const INVERSE: Attrs = Attrs(1 << 5);
    pub const HIDDEN: Attrs = Attrs(1 << 6);
    pub const STRIKE: Attrs = Attrs(1 << 7);

    /// Whether every flag of `flags` is set.
    pub const fn contains(self, flags: Attrs) -> bool {
        self.0 & flags.0 == flags.0
    }

    pub fn insert(&mut self, flags: Attrs) {
        self.0 |= flags.0;
    }

    pub fn remove(&mut self, flags: Attrs) {
        self.0 &= !flags.0;
    }
}

impl BitOr for Attrs {
    type Output = Attrs;

    fn bitor(self, other: Attrs) -> Attrs {
        Attrs(self.0 | other.0)
    }
}

/// A cell's part in its character: most characters take one cell, a double-width one (CJK, emoji) takes two.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Width {
    #[default]
    Single,
    /// First half of a double-width character: it holds the character.
    WideHead,
    /// Second half of a double-width character: it holds no character of its own.
    WideTail,
}

impl Width {
    /// Cells the cell's character covers from this cell on: two for the first half of a double-width character,
    /// else one (a second half is the one cell it is).
    pub const fn cells(self) -> usize {
        match self {
            Width::WideHead => 2,
            Width::Single | Width::WideTail => 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub fg: Color,
    pub bg: Color,
    pub attrs: Attrs,
    pub(crate) width: Width,
    /// Zero-width characters drawn with `ch` (combining marks, the rest of an emoji sequence): the entry of the
    /// row's table that holds them, read with the row's `marks`. With `attrs` and `width` it fills what would be
    /// padding: a cell stays 16 bytes.
    pub(crate) marks: Option<MarkRef>,
}

const _: () = assert!(size_of::<Cell>() == 16);

impl Cell {
    pub(crate) const BLANK: Cell =
        Cell { ch: ' ', fg: Color::Default, bg: Color::Default, attrs: Attrs::NONE, width: Width::Single, marks: None };

    /// An empty cell with the background `bg` (erasing keeps the current background, like xterm).
    pub(crate) const fn blank(bg: Color) -> Cell {
        Cell { bg, ..Cell::BLANK }
    }

    /// The cell's part in its character.
    pub const fn width(&self) -> Width {
        self.width
    }

    /// Second half of a double-width character: nothing is drawn or copied for it.
    pub const fn is_tail(&self) -> bool {
        matches!(self.width, Width::WideTail)
    }
}

impl Default for Cell {
    fn default() -> Self {
        Cell::BLANK
    }
}
