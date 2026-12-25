//! The parallax of the floating mode: the interface leans a little away from the pointer, so what lies higher shifts
//! against what lies lower. Each window leans by itself. A new frame is drawn only when something shifts by a whole
//! pixel of the screen, and none at all while the pointer rests.

use super::Movement;
use crate::anim;
use crate::geom::{V2, v2};
use crate::theme::{self, Palette};
use gpui::{
    App, BorrowAppContext as _, DispatchPhase, Global, IntoElement, MouseExitEvent, MouseMoveEvent, Pixels, Point,
    Styled as _, Window, WindowId, canvas, point, px,
};
use std::collections::HashMap;

/// How far a window leans: per axis -[`Lean::FULL`] to [`Lean::FULL`], 0 with the pointer in the middle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Lean(V2);

impl Lean {
    /// With the pointer at the window's edge.
    pub(super) const FULL: f32 = 0.8;
    /// The time in seconds in which most of the way to a new lean is done.
    const EASE: f32 = 0.07;
    /// Closer than this it has arrived.
    const ARRIVED: f32 = 0.005;

    /// The lean with the pointer at `at`.
    fn towards(at: Point<Pixels>, window: &Window) -> Lean {
        let size = window.viewport_size();
        let axis = |at: Pixels, length: Pixels| {
            let share = f32::from(at) / f32::from(length).max(1.0);
            (1.0 - 2.0 * share.clamp(0.0, 1.0)) * Self::FULL
        };
        Lean(v2(axis(at.x, size.width), axis(at.y, size.height)))
    }

    /// How `window` leans now.
    pub(super) fn of(window: &Window, cx: &App) -> Lean {
        cx.try_global::<Leans>()
            .and_then(|leans| leans.0.get(&window.window_handle().window_id()))
            .map_or_else(Lean::default, |leaning| leaning.now)
    }

    /// The shift of what sways by `sway` points, in whole pixels of the screen.
    pub(super) fn shift(self, sway: f32, window: &Window) -> Point<Pixels> {
        window.pixel_snap_point(point(px(self.0.x * sway), px(self.0.y * sway)))
    }

    /// This lean `seconds` later on its way to `target`.
    fn eased(self, target: Lean, seconds: f32) -> Lean {
        let left = v2(target.0.x - self.0.x, target.0.y - self.0.y);
        if left.x.abs() + left.y.abs() < Self::ARRIVED {
            return target;
        }
        let share = 1.0 - (-seconds / Self::EASE).exp();
        Lean(v2(self.0.x + left.x * share, self.0.y + left.y * share))
    }
}

/// A window on its way to a lean.
struct Leaning {
    now: Lean,
    target: Lean,
    /// [`anim::now`] of the last step; `None` while it stands still.
    stepped: Option<f64>,
}

/// The windows that lean.
#[derive(Default)]
struct Leans(HashMap<WindowId, Leaning>);

impl Global for Leans {}

/// An invisible element that lets its window lean with the pointer; nothing where nothing would shift.
pub fn follow_pointer(p: &Palette, cx: &App) -> Option<impl IntoElement + use<>> {
    let movement = p.material.movement().filter(|m| m.sways())?;
    if theme::settings(cx).is_none_or(anim::transitions_off) {
        return None;
    }
    let tracker = canvas(
        |_, _, _| {},
        move |_, _, window, _| {
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                // What is being dragged is measured from where it was taken: nothing shifts meanwhile.
                if phase == DispatchPhase::Capture && e.pressed_button.is_none() {
                    lean(Lean::towards(e.position, window), movement, window, cx);
                }
            });
            window.on_mouse_event(move |_: &MouseExitEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    lean(Lean::default(), movement, window, cx);
                }
            });
        },
    );
    Some(tracker.absolute().size_0())
}

/// Sends `window` on its way to `target`.
fn lean(target: Lean, movement: Movement, window: &mut Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    let open: Vec<WindowId> = cx.windows().iter().map(|w| w.window_id()).collect();
    let starts = cx.update_default_global::<Leans, _>(|leans, _| {
        leans.0.retain(|other, _| *other == id || open.contains(other));
        let leaning =
            leans.0.entry(id).or_insert(Leaning { now: Lean::default(), target: Lean::default(), stepped: None });
        leaning.target = target;
        let starts = leaning.stepped.is_none() && leaning.now != target;
        if starts {
            leaning.stepped = Some(anim::now());
        }
        starts
    });
    if starts {
        window.on_next_frame(move |window, cx| step(movement, window, cx));
    }
}

/// One step on the way, and the next one unless it has arrived.
fn step(movement: Movement, window: &mut Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    let time = anim::now();
    let Some((before, after, arrived)) = cx.update_global::<Leans, _>(|leans, _| {
        let leaning = leans.0.get_mut(&id)?;
        let before = leaning.now;
        let seconds = leaning.stepped.map_or(0.0, |last| (time - last) as f32);
        leaning.now = before.eased(leaning.target, seconds);
        let arrived = leaning.now == leaning.target;
        leaning.stepped = (!arrived).then_some(time);
        Some((before, leaning.now, arrived))
    }) else {
        return;
    };
    if movement.shifts_between(before, after, window) {
        window.refresh();
    }
    if !arrived {
        window.on_next_frame(move |window, cx| step(movement, window, cx));
    }
}
