//! The cursor's position and pen, and what DECSC saves of it: plain values the writer keeps.

use super::cell::Color;

/// Colors and attributes new characters get (set by SGR).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Pen {
    pub(crate) fg: Color,
    pub(crate) bg: Color,
    pub(crate) attrs: u16,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Cursor {
    pub(crate) row: usize,
    pub(crate) col: usize,
    pub(crate) pen: Pen,
    /// The last column was written: the next character wraps first (xterm's delayed wrap).
    pub(crate) pending_wrap: bool,
}

/// What DECSC saves.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Saved {
    pub(crate) cursor: Cursor,
    pub(crate) origin: bool,
    pub(crate) charsets: [bool; 2],
    pub(crate) gl: usize,
}
