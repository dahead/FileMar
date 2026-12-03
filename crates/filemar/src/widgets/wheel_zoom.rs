//! Ctrl+mouse wheel zoom over a pane (navigation pane, preview pane): an invisible layer over the pane that takes
//! Ctrl+wheel before the pane's scrolling sees it and turns it into zoom steps (a wheel notch is one step; touchpads
//! add up their small deltas). Without Ctrl the wheel scrolls as usual.

use filemar_core::zoom::ZoomStep;
use gpui::{
    App, DispatchPhase, HitboxBehavior, IntoElement, ScrollDelta, ScrollWheelEvent, Styled as _, Window, canvas,
};
use std::cell::Cell;

/// GPUI reports a wheel notch as 3 lines (Linux: its `SCROLL_LINES`; Windows: the system's "lines per notch").
const LINES_PER_NOTCH: f32 = 3.0;
/// Touchpad pixels that make one zoom step.
const PIXELS_PER_STEP: f32 = 50.0;

thread_local! {
    /// Wheel movement not yet turned into a step (one pane zooms at a time, so they share it).
    static REST: Cell<f32> = const { Cell::new(0.0) };
}

/// The layer for the pane it is laid over (it fills its positioned parent): `step(zoom, window, cx)` runs per zoom
/// step.
pub(crate) fn ctrl_wheel(step: impl Fn(ZoomStep, &mut Window, &mut App) + 'static) -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox, window, _| {
            window.on_mouse_event(move |e: &ScrollWheelEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture || !e.modifiers.control || !hitbox.is_hovered(window) {
                    return;
                }
                // The pane's scrolling and the window's list zoom stay out of it.
                cx.stop_propagation();
                let notches = match e.delta {
                    ScrollDelta::Lines(l) => l.y / LINES_PER_NOTCH,
                    ScrollDelta::Pixels(p) => f32::from(p.y) / PIXELS_PER_STEP,
                };
                let rest = REST.get() + notches;
                if rest.abs() >= 1.0 {
                    REST.set(rest - rest.signum());
                    step(if rest > 0.0 { ZoomStep::In } else { ZoomStep::Out }, window, cx);
                } else {
                    REST.set(rest);
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}
