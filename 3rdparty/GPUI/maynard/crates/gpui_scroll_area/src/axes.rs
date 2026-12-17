//! What a scroll area scrolls ([`ScrollAxes`]), said by its owner instead of guessed from its content.

use gpui::{Axis, StatefulInteractiveElement};

/// The directions a scroll area moves its content in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollAxes {
    /// Up and down only.
    Vertical,
    /// Left and right only.
    Horizontal,
    /// Both ways.
    Both,
}

impl ScrollAxes {
    /// Whether the area scrolls along `axis`.
    pub fn scrolls(self, axis: Axis) -> bool {
        match self {
            ScrollAxes::Vertical => axis == Axis::Vertical,
            ScrollAxes::Horizontal => axis == Axis::Horizontal,
            ScrollAxes::Both => true,
        }
    }

    /// The axes the area scrolls along, each once.
    pub fn axes(self) -> impl Iterator<Item = Axis> {
        [Axis::Vertical, Axis::Horizontal]
            .into_iter()
            .filter(move |axis| self.scrolls(*axis))
    }

    /// Whether two scroll bars can show at once, so each leaves the corner where they meet to the other.
    pub(crate) fn shares_corner(self) -> bool {
        match self {
            ScrollAxes::Vertical | ScrollAxes::Horizontal => false,
            ScrollAxes::Both => true,
        }
    }

    /// `element` made to scroll its overflowing content along these axes.
    pub(crate) fn overflow<E: StatefulInteractiveElement>(self, element: E) -> E {
        match self {
            ScrollAxes::Vertical => element.overflow_y_scroll(),
            ScrollAxes::Horizontal => element.overflow_x_scroll(),
            ScrollAxes::Both => element.overflow_scroll(),
        }
    }
}
