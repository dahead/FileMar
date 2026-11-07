//! Pointer drags that must follow the mouse outside the element that started them (splitters, panel edges): while
//! a drag runs, the owner adds [`tracker`] to its tree; it listens to every mouse move and the release in the
//! window and hands them to the owner.

use gpui::{
    AnyElement, App, Context, IntoElement, MouseMoveEvent, MouseUpEvent, Pixels, Point, Styled as _, Window, canvas,
};

/// Follows the pointer for `view` until the button is released: `on_move` gets every position (window
/// coordinates), `on_up` the end of the drag.
pub fn tracker<V: 'static>(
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
