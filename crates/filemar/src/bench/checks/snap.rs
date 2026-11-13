//! Part of the `windows` group: the title bar's caption buttons and window snapping.
//!
//! - Everywhere: a press on the maximize button starts no window move (the move swallowed the button's click on
//!   Windows, so only a double click maximized), while a press on free title bar space does.
//! - Where the platform sends real input (Windows): one click on the maximize button maximizes and a second one
//!   restores; Win+Up / Win+Down maximize and restore, Win+Left / Win+Right snap the window to a screen half and
//!   back (only with "Snap windows" on). These keys go to the foreground window: do not use the desktop meanwhile.

use super::super::check::{Env, StepFn, act, frames, wait_until};
use crate::theme::metrics as m;
use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput, point, px};
use std::time::Duration;

/// Window placement in logical pixels: the window's bounds and its display's work area, both `(x, y, w, h)`.
type Placement = ([f32; 4], [f32; 4]);

#[derive(Default)]
pub struct State {
    /// Real input reaches the system here.
    real: bool,
    /// ... and the system snaps windows (Windows: "Snap windows" is on).
    snaps: bool,
    before: Option<Placement>,
}

fn placement(e: &mut Env) -> Option<Placement> {
    e.root(|_, window, cx| {
        let b = window.bounds();
        let work = window.display(cx)?.visible_bounds();
        let rect = |r: gpui::Bounds<gpui::Pixels>| [r.origin.x, r.origin.y, r.size.width, r.size.height].map(f32::from);
        Some((rect(b), rect(work)))
    })
    .flatten()
}

fn maximized(e: &mut Env) -> bool {
    e.root(|_, window, _| window.is_maximized()).unwrap_or_default()
}

/// Presses (and lets go) the left button at `x` in the title bar and tells whether the press armed a window move.
fn press_arms_move(e: &mut Env, x: f32) -> bool {
    let position = point(px(x), px(m::TITLE_BAR_HEIGHT / 2.0));
    let modifiers = Modifiers::default();
    let down = MouseDownEvent { button: MouseButton::Left, position, modifiers, click_count: 1, first_mouse: false };
    e.input(PlatformInput::MouseDown(down));
    // Let go below the title bar: no click on the button; the flag is cleared for the next press.
    let armed = e.root(|root, _, _| root.bench_title_move(true)).unwrap_or_default();
    let up = MouseUpEvent { button: MouseButton::Left, position: point(px(x), px(300.0)), modifiers, click_count: 1 };
    e.input(PlatformInput::MouseUp(up));
    armed
}

/// The middle of the maximize button, in physical pixels of the client area.
fn maximize_button(e: &mut Env) -> (i32, i32) {
    let (w, _) = e.viewport();
    let scale = e.root(|_, window, _| window.scale_factor()).unwrap_or(1.0);
    let x = (w - 1.5 * m::CAPTION_BUTTON_WIDTH) * scale;
    ((x.round()) as i32, (m::TITLE_BAR_HEIGHT / 2.0 * scale).round() as i32)
}

fn click_maximize(e: &mut Env) -> bool {
    let at = maximize_button(e);
    let native = e.root(|_, window, _| crate::app::native_window(window)).flatten();
    native.is_some_and(|native| e.shared().platform.send_click(native, at, 1))
}

fn chord(e: &mut Env, keys: &[&str]) -> bool {
    e.shared().platform.send_chord(keys)
}

/// A step that waits up to 3 s for the window to be maximized (`true`) or not.
fn until_maximized(want: bool) -> StepFn<State> {
    wait_until(Duration::from_secs(3), move |s: &mut State, e: &mut Env| !s.real || maximized(e) == want)
}

/// Whether the window fills the left (`left`) or right half of its work area, give or take the invisible
/// resize border Windows keeps around snapped windows.
fn on_half(p: Placement, left: bool) -> bool {
    let ([x, _, w, _], [wx, _, ww, _]) = p;
    let edge = if left { (x - wx).abs() } else { (x + w - (wx + ww)).abs() };
    edge <= 16.0 && (w - ww / 2.0).abs() <= 32.0
}

fn same_place(a: Option<Placement>, b: Option<Placement>) -> bool {
    match (a, b) {
        (Some((a, _)), Some((b, _))) => a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 2.0),
        _ => false,
    }
}

fn describe(p: Option<Placement>) -> String {
    p.map_or("unknown".into(), |(b, w)| format!("window {b:?} in work area {w:?}"))
}

/// Checks `name` against the window as it is now: `ok` gets whether it is maximized and where it is.
fn check_window(e: &mut Env, name: &str, ok: impl FnOnce(bool, Option<Placement>) -> bool) {
    let (max, p) = (maximized(e), placement(e));
    e.check(name, ok(max, p), describe(p));
}

pub fn steps() -> Vec<StepFn<State>> {
    let half = |left: bool| {
        wait_until(Duration::from_secs(3), move |s: &mut State, e: &mut Env| {
            !s.snaps || placement(e).is_some_and(|p| on_half(p, left))
        })
    };
    let back = |snapped: bool| {
        wait_until(Duration::from_secs(3), move |s: &mut State, e: &mut Env| {
            !s.real || (snapped && !s.snaps) || same_place(placement(e), s.before)
        })
    };
    vec![
        act(|s: &mut State, e| {
            let (w, _) = e.viewport();
            let on_button = press_arms_move(e, w - 1.5 * m::CAPTION_BUTTON_WIDTH);
            let free = press_arms_move(e, w - 3.0 * m::CAPTION_BUTTON_WIDTH - m::TITLE_BAR_RIGHT_GAP / 2.0);
            e.check("A press on the maximize button starts no window move", !on_button, format!("armed: {on_button}"));
            e.check("A press on free title bar space can move the window", free, format!("armed: {free}"));
            if maximized(e) {
                e.root(|root, window, cx| root.toggle_maximized(window, cx));
            }
            s.before = None;
        }),
        until_maximized(false),
        frames(3),
        act(|s: &mut State, e| {
            s.before = placement(e);
            s.real = click_maximize(e);
            if !s.real {
                e.note("no real input on this platform: caption button clicks and snap keys not checked");
            }
        }),
        until_maximized(true),
        act(|s: &mut State, e| {
            if s.real {
                check_window(e, "One click on the maximize button maximizes", |max, _| max);
                click_maximize(e);
            }
        }),
        until_maximized(false),
        act(|s: &mut State, e| {
            if s.real {
                check_window(e, "A second click restores", |max, _| !max);
                chord(e, &["win", "up"]);
            }
        }),
        until_maximized(true),
        act(|s: &mut State, e| {
            if s.real {
                check_window(e, "Win+Up maximizes", |max, _| max);
                chord(e, &["win", "down"]);
            }
        }),
        until_maximized(false),
        back(false),
        act(|s: &mut State, e| {
            if s.real {
                let before = s.before;
                check_window(e, "Win+Down restores the size before", |_, p| same_place(p, before));
                s.snaps = e.shared().platform.window_snapping() != Some(false);
                if s.snaps {
                    chord(e, &["win", "left"]);
                } else {
                    e.note("\"Snap windows\" is off in the system settings: Win+Left / Win+Right not checked");
                }
            }
        }),
        half(true),
        act(|s: &mut State, e| {
            if s.snaps {
                check_window(e, "Win+Left snaps to the left half", |_, p| p.is_some_and(|p| on_half(p, true)));
                // Snap assist offers the other windows for the other half: Esc closes it, the window stays.
                chord(e, &["escape"]);
                chord(e, &["win", "right"]);
            }
        }),
        back(true),
        act(|s: &mut State, e| {
            if s.snaps {
                let before = s.before;
                check_window(e, "Win+Right brings it back", |_, p| same_place(p, before));
                chord(e, &["win", "right"]);
            }
        }),
        half(false),
        act(|s: &mut State, e| {
            if s.snaps {
                check_window(e, "Win+Right snaps to the right half", |_, p| p.is_some_and(|p| on_half(p, false)));
                chord(e, &["escape"]);
                chord(e, &["win", "left"]);
            }
        }),
        back(true),
        act(|s: &mut State, e| {
            if s.snaps {
                let before = s.before;
                check_window(e, "Win+Left brings it back", |_, p| same_place(p, before));
            }
        }),
    ]
}
