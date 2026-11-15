//! Scroll areas: a vertically scrolling container tied to a [`ScrollHandle`] and a thin overlay scroll bar
//! (Fluent: shown only when the content is taller than the area). The bar reads the handle's layout of the last
//! frame; scrolling redraws the window, so it follows the wheel. Keyboard focus moved into the area by Tab scrolls
//! the focused control into view.

use crate::theme::{Palette, mix};
use gpui::{
    Div, ElementId, InteractiveElement as _, ParentElement as _, ScrollHandle, Stateful,
    StatefulInteractiveElement as _, Styled as _, div, px,
};

/// A container that scrolls vertically; put it in a parent with a bounded height (`flex_1().min_h_0()`). A control
/// inside it that gets the keyboard focus by Tab is scrolled into view.
pub fn scroll_y(id: impl Into<ElementId>, handle: &ScrollHandle) -> Stateful<Div> {
    div()
        .on_children_prepainted(super::focus::reveal_listener(handle.clone()))
        .id(id)
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .track_scroll(handle)
}

/// `content` scrolling vertically with an overlay scroll bar on the right; fills its parent.
pub fn scroll_area(
    id: impl Into<ElementId>,
    handle: &ScrollHandle,
    content: impl gpui::IntoElement,
    p: &Palette,
) -> Div {
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(scroll_y(id, handle).size_full().child(content))
        .children(scrollbar(handle, p))
}

/// The thumb of a vertical scroll bar for `handle`, or `None` when everything fits.
pub fn scrollbar(handle: &ScrollHandle, p: &Palette) -> Option<Div> {
    let viewport = f32::from(handle.bounds().size.height);
    let max = f32::from(handle.max_offset().y);
    if viewport <= 0.0 || max <= 0.5 {
        return None;
    }
    let content = viewport + max;
    let thumb = (viewport * viewport / content).max(24.0);
    let offset = (-f32::from(handle.offset().y)).clamp(0.0, max);
    let top = (viewport - thumb) * offset / max;
    Some(
        div()
            .absolute()
            .top_0()
            .right(px(2.0))
            .h_full()
            .w(px(4.0))
            .child(div().absolute().top(px(top)).w_full().h(px(thumb)).rounded(px(2.0)).bg(mix(p.layer, p.text, 0.35))),
    )
}
