//! What the last paint of a field left behind for the pointer and the input method: the field's bounds, how far
//! the text is moved sideways to keep the caret in view, and whether the field had the focus ([`Painted`]); for a
//! one-line field also its shaped line ([`PaintedLine`]). Also the arithmetic of keeping the caret in view.

use super::buffer::EditBuffer;
use gpui::{Bounds, Pixels, Point, ShapedLine, Window, point};
use std::ops::Range;

/// Width of the caret.
pub(super) const CARET: f32 = 1.5;

/// How far a line of `line` width is moved to the left in a field of `field` width, so the caret at `caret` (from
/// the line's start) is inside the field: the smallest move away from `scroll`, the move before. A line that fits
/// is not moved, and no room is left empty after the line's end (but for the caret).
pub(super) fn scroll_for(scroll: f32, caret: f32, line: f32, field: f32) -> f32 {
    let scroll = scroll.min(caret).max(caret + CARET - field);
    scroll.min(line + CARET - field).max(0.0)
}

/// Room kept between a target scrolled into view and the edge of the area around it.
const REVEAL_MARGIN: f32 = 8.0;

/// The scroll offset (0 or below, as GPUI counts it) that shows a target `top` below the area's top edge (at the
/// current `offset`) and `height` tall in an area `view` tall: the smallest move, with a margin; a target taller
/// than the area shows its top.
pub fn scrolled_into_view(offset: f32, top: f32, height: f32, view: f32, max: f32) -> f32 {
    let margin = REVEAL_MARGIN.min((view - height).max(0.0) / 2.0);
    let moved = if top < margin || height > view {
        offset - top + margin
    } else if top + height > view - margin {
        offset - (top + height - view + margin)
    } else {
        offset
    };
    moved.clamp(-max.max(0.0), 0.0)
}

#[derive(Default)]
pub(super) struct Painted {
    bounds: Option<Bounds<Pixels>>,
    /// How far the line is moved to the left so the caret stays inside the field.
    scroll_x: Pixels,
    /// Had the focus in the last frame (a field reached by Tab scrolls into view once).
    was_focused: bool,
}

impl Painted {
    pub(super) fn bounds(&self) -> Option<Bounds<Pixels>> {
        self.bounds
    }

    pub(super) fn scroll_x(&self) -> Pixels {
        self.scroll_x
    }

    pub(super) fn was_focused(&self) -> bool {
        self.was_focused
    }

    /// The horizontal scroll and the focus prepaint found. Returns whether the field has just got the focus by
    /// keyboard (the host then moves it into view, once; the user may scroll it away again).
    pub(super) fn update(&mut self, scroll: Pixels, focused: bool, window: &Window) -> bool {
        self.scroll_x = scroll;
        let revealed = focused && !self.was_focused && window.last_input_was_keyboard();
        self.was_focused = focused;
        revealed
    }

    /// The field was painted at `bounds`.
    pub(super) fn set_bounds(&mut self, bounds: Bounds<Pixels>) {
        self.bounds = Some(bounds);
    }
}

/// The line of a one-line field as it was last painted (none before the first paint).
#[derive(Default)]
pub(super) struct PaintedLine(Option<Box<ShapedLine>>);

impl PaintedLine {
    /// The field painted `line`.
    pub(super) fn record(&mut self, line: ShapedLine) {
        self.0 = Some(Box::new(line));
    }

    /// The text offset under the pointer.
    pub(super) fn index_at(
        &self,
        buffer: &EditBuffer,
        painted: &Painted,
        position: Point<Pixels>,
    ) -> usize {
        let (Some(bounds), Some(line)) = (painted.bounds.as_ref(), self.0.as_ref()) else {
            return 0;
        };
        let text = buffer.text();
        if text.is_empty() || position.y < bounds.top() {
            return 0;
        }
        if position.y > bounds.bottom() {
            return text.len();
        }
        // A masked field shows one star per byte: a position between the stars of one character is moved to its start.
        buffer.char_floor(line.closest_index_for_x(position.x - bounds.left() + painted.scroll_x))
    }

    /// Where the bytes `range` are drawn in a field at `bounds` (for the input method).
    pub(super) fn bounds_for(
        &self,
        painted: &Painted,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
    ) -> Option<Bounds<Pixels>> {
        let layout = self.0.as_ref()?;
        let left = bounds.left() - painted.scroll_x;
        Some(Bounds::from_corners(
            point(left + layout.x_for_index(range.start), bounds.top()),
            point(left + layout.x_for_index(range.end), bounds.bottom()),
        ))
    }

    /// The text offset of the character at window point `p`, if `p` is on it.
    pub(super) fn character_at(
        &self,
        buffer: &EditBuffer,
        painted: &Painted,
        p: Point<Pixels>,
    ) -> Option<usize> {
        let local = painted.bounds?.localize(&p)?;
        let index = self.0.as_ref()?.index_for_x(local.x + painted.scroll_x)?;
        Some(buffer.char_floor(index))
    }
}
