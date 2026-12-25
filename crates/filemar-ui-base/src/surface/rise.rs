//! How far the interface has risen into the floating mode: it rises when the mode is switched on and sinks back when
//! it is switched off. One value for the whole program, taken once per frame of a window, so that everything in the
//! frame is at the same height.

use crate::anim::{self, Anim};
use crate::theme::{self, metrics as m};
use gpui::{App, BorrowAppContext as _, Global, Window};

/// A step on the way from the flat interface to the floating one. Few steps, as each has a palette of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rise(u8);

impl Rise {
    /// Flat.
    pub(crate) const DOWN: Rise = Rise(0);
    /// Floating.
    pub(crate) const UP: Rise = Rise(Self::STEPS);
    /// As many as a rise has frames at 60 per second.
    const STEPS: u8 = 20;

    /// Where the interface rests with the mode `on` or off.
    fn resting(on: bool) -> Rise {
        if on { Rise::UP } else { Rise::DOWN }
    }

    /// The step nearest to `share` (0 flat, 1 floating).
    fn nearest(share: f32) -> Rise {
        Rise((share.clamp(0.0, 1.0) * f32::from(Self::STEPS)).round() as u8)
    }

    /// 0 flat, 1 floating.
    pub(crate) fn share(self) -> f32 {
        f32::from(self.0) / f32::from(Self::STEPS)
    }

    /// Where the interface is now.
    pub(crate) fn now(cx: &App) -> Rise {
        cx.try_global::<Rising>()
            .map_or_else(|| Rise::resting(theme::settings(cx).is_some_and(|s| s.floating.on)), |r| r.shown)
    }
}

/// The interface on its way up or down.
struct Rising {
    anim: Anim,
    /// The step this frame shows.
    shown: Rise,
}

impl Global for Rising {}

/// Lets the interface rise or sink as the settings say; a window calls it before it draws anything. While it moves,
/// the window draws itself again.
pub fn follow_floating(window: &Window, cx: &mut App) {
    let Some((on, still)) = theme::settings(cx).map(|s| (s.floating.on, anim::transitions_off(s))) else { return };
    let target = if on { 1.0 } else { 0.0 };
    // The program starts with the interface where it was left.
    if !cx.has_global::<Rising>() {
        cx.set_global(Rising { anim: Anim::new(target), shown: Rise::resting(on) });
    }
    let (now, duration) = (anim::now(), if still { 0.0 } else { m::FLOATING_RISE.as_secs_f32() });
    let moving = cx.update_global::<Rising, _>(|rising, _| {
        rising.anim.set(target, now, duration);
        rising.shown = Rise::nearest(rising.anim.get(now, duration));
        rising.anim.is_moving(now, duration)
    });
    if moving {
        window.on_next_frame(|window, _| window.refresh());
    }
}
