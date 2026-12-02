//! Scroll areas: a vertically scrolling container tied to a [`ScrollHandle`] and a thin overlay scroll bar
//! (Fluent: shown only when the content is taller than the area, wider under the pointer, draggable). The bar reads
//! the handle's layout of the last frame; scrolling redraws the window, so it follows the wheel. Keyboard focus moved into the area by Tab scrolls
//! the focused control into view.

use filemar_ui_base::theme::{Palette, mix};
use gpui::{
    AnyElement, Bounds, Div, ElementId, Entity, Hitbox, HitboxBehavior, InteractiveElement as _, IntoElement as _,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, ScrollHandle, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, fill, point, px, size,
};

/// A container that scrolls vertically; put it in a parent with a bounded height (`flex_1().min_h_0()`). A control
/// inside it that gets the keyboard focus by Tab is scrolled into view.
pub(crate) fn scroll_y(id: impl Into<ElementId>, handle: &ScrollHandle) -> Stateful<Div> {
    div()
        .on_children_prepainted(super::focus::reveal_listener(handle.clone()))
        .id(id)
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .track_scroll(handle)
}

/// `children` scrolling vertically with an overlay scroll bar on the right (`right` keeps space for it); fills its
/// parent. The children sit directly in the scrolling container, so [`ScrollHandle::scroll_to_top_of_item`] finds
/// each one by its index.
pub(crate) fn scroll_area(
    id: impl Into<ElementId>,
    handle: &ScrollHandle,
    children: Vec<AnyElement>,
    right: f32,
    p: &Palette,
) -> Div {
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(scroll_y(id, handle).size_full().pr(px(right)).children(children))
        .children(scrollbar(handle, p))
}

/// Width of the bar's area at the right edge (pointer target); the thumb drawn in it is thinner.
const BAR_WIDTH: f32 = 12.0;
/// Thumb width at rest and while hovered or dragged (Fluent: the bar grows under the pointer).
const THUMB_THIN: f32 = 4.0;
const THUMB_WIDE: f32 = 7.0;
const THUMB_MIN: f32 = 24.0;

/// The bar's geometry for the last layout of a scroll handle.
#[derive(Clone, Copy)]
struct Bar {
    viewport: f32,
    max: f32,
    thumb: f32,
    /// Thumb top, from the top of the bar.
    top: f32,
}

impl Bar {
    /// `None` when everything fits.
    fn of(handle: &ScrollHandle) -> Option<Bar> {
        let viewport = f32::from(handle.bounds().size.height);
        let max = f32::from(handle.max_offset().y);
        if viewport <= 0.0 || max <= 0.5 {
            return None;
        }
        let thumb = (viewport * viewport / (viewport + max)).clamp(THUMB_MIN.min(viewport), viewport);
        let offset = (-f32::from(handle.offset().y)).clamp(0.0, max);
        Some(Bar { viewport, max, thumb, top: (viewport - thumb) * offset / max })
    }

    /// Scrolls so the thumb's top lands at `top`.
    fn scroll_to(&self, handle: &ScrollHandle, top: f32) {
        let room = (self.viewport - self.thumb).max(1.0);
        let offset = (top / room).clamp(0.0, 1.0) * self.max;
        handle.set_offset(point(handle.offset().x, px(-offset)));
    }
}

/// A vertical overlay scroll bar for `handle`, or `None` when everything fits. Dragging the thumb scrolls (the drag
/// goes on outside the bar until the button is released); a press beside the thumb moves it there.
pub(crate) fn scrollbar(handle: &ScrollHandle, p: &Palette) -> Option<AnyElement> {
    Bar::of(handle)?;
    let (rest, active) = (mix(p.layer, p.text, 0.35), mix(p.layer, p.text, 0.55));
    let handle = handle.clone();
    let element = canvas(
        |bounds, window, cx| {
            // Where the thumb was grabbed (from its top) while a drag runs.
            let grab = window.use_keyed_state("scrollbar-grab", cx, |_, _| None::<f32>);
            (window.insert_hitbox(bounds, HitboxBehavior::BlockMouseExceptScroll), grab)
        },
        move |bounds, (hitbox, grab), window, cx| {
            let Some(bar) = Bar::of(&handle) else { return };
            let dragging = grab.read(cx).is_some();
            let hovered = hitbox.is_hovered(window);
            let w = if dragging || hovered { THUMB_WIDE } else { THUMB_THIN };
            let thumb = Bounds::new(
                point(bounds.right() - px(2.0 + w), bounds.top() + px(bar.top)),
                size(px(w), px(bar.thumb)),
            );
            let color = if dragging || hovered { active } else { rest };
            window.paint_quad(fill(thumb, color).corner_radii(px(w / 2.0)));
            listen(handle.clone(), hitbox, grab, bounds, hovered, dragging, window);
        },
    );
    Some(element.absolute().top_0().right_0().h_full().w(px(BAR_WIDTH)).into_any_element())
}

/// The bar's mouse listeners of this frame: a press on the bar, the hover change (repaint), and while a drag runs
/// every move and the release anywhere in the window.
fn listen(
    handle: ScrollHandle,
    hitbox: Hitbox,
    grab: Entity<Option<f32>>,
    bounds: Bounds<Pixels>,
    hovered: bool,
    dragging: bool,
    window: &mut Window,
) {
    let (h, hb, g) = (handle.clone(), hitbox.clone(), grab.clone());
    window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
        if !phase.bubble() || e.button != MouseButton::Left || !hb.is_hovered(window) {
            return;
        }
        let Some(bar) = Bar::of(&h) else { return };
        let y = f32::from(e.position.y - bounds.top());
        let on_thumb = (bar.top..=bar.top + bar.thumb).contains(&y);
        let at = if on_thumb { y - bar.top } else { bar.thumb / 2.0 };
        bar.scroll_to(&h, y - at);
        g.update(cx, |g, _| *g = Some(at));
        cx.stop_propagation();
        window.refresh();
    });
    window.on_mouse_event(move |_: &MouseMoveEvent, phase, window, _| {
        if phase.bubble() && hitbox.is_hovered(window) != hovered {
            window.refresh();
        }
    });
    if !dragging {
        return;
    }
    let g = grab.clone();
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
        if !phase.capture() {
            return;
        }
        let at = *g.read(cx);
        match (at, Bar::of(&handle)) {
            (Some(at), Some(bar)) if e.pressed_button == Some(MouseButton::Left) => {
                bar.scroll_to(&handle, f32::from(e.position.y - bounds.top()) - at);
            }
            // Released outside the window: the drag is over.
            _ => g.update(cx, |g, _| *g = None),
        }
        window.refresh();
    });
    window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
        if phase.capture() {
            grab.update(cx, |g, _| *g = None);
            window.refresh();
        }
    });
}
