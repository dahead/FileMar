//! filemar's scroll areas: maynard's `gpui_scroll_area` (a thin overlay scroll bar, shown only when the content is
//! longer than the area, wider under the pointer, draggable; a control that gets the focus by keyboard is scrolled
//! into view through every area around it) in the palette's colors.

use filemar_ui_base::theme::{Palette, mix};
use gpui::{ElementId, ScrollHandle, Styled as _};
use gpui_scroll_area::{ScrollArea, ScrollAxes, ScrollbarStyle, Thumb, scroll_area};

/// The thumb of every scroll bar.
pub(crate) fn style(p: &Palette) -> ScrollbarStyle {
    let form = p.look.sizes().scroll_thumb;
    let thumb = |share, width| Thumb { color: mix(p.layer, p.text, share).into(), width, radius: form.radius };
    ScrollbarStyle { rest: thumb(0.35, form.width), active: thumb(0.55, form.active_width) }
}

/// A column that scrolls vertically, tracked by `handle`; give it a bounded height (`flex_1().min_h_0()` in a
/// column, or `max_h`). Its children sit directly in the scrolling element, so
/// [`ScrollHandle::scroll_to_top_of_item`] finds each one by its index.
pub(crate) fn scroll_y(id: impl Into<ElementId>, handle: &ScrollHandle, p: &Palette) -> ScrollArea {
    scroll_area(id, handle, ScrollAxes::Vertical, style(p)).flex().flex_col()
}
