//! filemar's scroll areas: maynard's `gpui_scroll_area` (a thin overlay scroll bar, shown only when the content is
//! longer than the area, wider under the pointer, draggable; a control that gets the focus by keyboard is scrolled
//! into view through every area around it) in the palette's colors.

use filemar_ui_base::theme::{Palette, mix};
use gpui::{ElementId, ScrollHandle, Styled as _};
use gpui_scroll_area::{ScrollArea, ScrollAxes, ScrollbarColors, scroll_area};

/// The thumb of every scroll bar.
pub(crate) fn colors(p: &Palette) -> ScrollbarColors {
    ScrollbarColors { rest: mix(p.layer, p.text, 0.35).into(), active: mix(p.layer, p.text, 0.55).into() }
}

/// A column that scrolls vertically, tracked by `handle`; give it a bounded height (`flex_1().min_h_0()` in a
/// column, or `max_h`). Its children sit directly in the scrolling element, so
/// [`ScrollHandle::scroll_to_top_of_item`] finds each one by its index.
pub(crate) fn scroll_y(id: impl Into<ElementId>, handle: &ScrollHandle, p: &Palette) -> ScrollArea {
    scroll_area(id, handle, ScrollAxes::Vertical, colors(p)).flex().flex_col()
}
