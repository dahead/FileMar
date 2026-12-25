//! Pointer drags that must follow the mouse outside the element that started them (splitters, panel edges): while
//! a drag runs, the owner adds [`tracker`] to its tree; it listens to every mouse move and the release in the
//! window and hands them to the owner. [`DragLabel`] is the name under the pointer while an entry of a list is
//! dragged to a new place (settings lists, the navigation pane).

use filemar_ui_base::theme::look::{Dress as _, Part, State};
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, App, Context, IntoElement, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point, Render,
    SharedString, Styled as _, Window, canvas, div, px,
};

/// Follows the pointer for `view` until the button is released: `on_move` gets every position (window
/// coordinates), `on_up` the end of the drag.
pub(crate) fn tracker<V: 'static>(
    cx: &mut Context<V>,
    on_move: fn(&mut V, Point<Pixels>, &mut Window, &mut Context<V>),
    on_up: fn(&mut V, &mut Window, &mut Context<V>),
) -> AnyElement {
    let view = cx.entity().downgrade();
    canvas(
        |_, _, _| (),
        move |_, (), window: &mut Window, _: &mut App| {
            let moved = view.clone();
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                if phase.capture() {
                    let _ = moved.update(cx, |v, cx| on_move(v, e.position, window, cx));
                }
            });
            let released = view.clone();
            window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                if phase.capture() {
                    let _ = released.update(cx, |v, cx| on_up(v, window, cx));
                }
            });
        },
    )
    .absolute()
    .size_0()
    .into_any_element()
}

/// The label under the pointer while an entry of a list is dragged to a new place.
pub(crate) struct DragLabel {
    pub(crate) name: SharedString,
    pub(crate) p: &'static Palette,
}

impl Render for DragLabel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let p = self.p;
        div()
            .px(px(m::SETTINGS_SPACE_M))
            .py(px(m::SETTINGS_SPACE_S))
            .rounded(px(m::RADIUS_CONTROL as f32))
            .border_1()
            .dress(&p.surface(Part::Popup, State::Rest))
            .text_color(p.text)
            .child(self.name.clone())
    }
}
