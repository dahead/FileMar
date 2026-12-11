//! Sizes and colors of the column view (this crate): columns of one width side by side, a hairline between them,
//! rows as high as the details view's with a small arrow at the right end of a folder's row. The active column's
//! ground is a trace lighter than the others'; in a parent folder's column the row the way leads through lies on
//! gray.

use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::Rgba;

/// The box of a folder row's arrow and the room between it and the row's right end.
pub(crate) const ARROW: f32 = 12.0;
pub(crate) const ARROW_PAD: f32 = 6.0;
/// The arrow's line width.
pub(crate) const ARROW_LINE: f32 = 1.4;
/// Room a row keeps free of its name at its right end, for the arrow.
pub(crate) const ARROW_ROOM: f32 = ARROW + ARROW_PAD + 2.0;
/// Width of the hairline at a column's right edge.
pub(crate) const DIVIDER: f32 = 1.0;

/// The active column's ground: the content color, a trace lighter in the dark themes and darker in the light ones.
pub(crate) fn active_ground(p: &Palette) -> Rgba {
    mix(p.content, p.text, 0.02)
}

/// The ground of the row the way to the shown folder leads through, in a parent folder's column.
pub(crate) fn way_fill(p: &Palette) -> Rgba {
    mix(p.content, p.text, 0.10)
}

/// The height of every column's rows for icons of `icon` points: the details view's.
pub(crate) fn row_height(icon: f32) -> f32 {
    (icon + m::ZOOM_ROW_PAD).max(m::LIST_ROW_HEIGHT)
}
