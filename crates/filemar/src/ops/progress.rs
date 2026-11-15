//! Progress bars of the file operations: a thin bar that glides to the reported value and never moves backwards
//! ([`Glide`]); unknown progress shows a calm moving segment (a static track with reduced motion).

use crate::theme::{Palette, metrics as m};
use gpui::{Div, ParentElement as _, Rgba, Styled as _, div, px, relative};
use std::cell::Cell;
use std::sync::OnceLock;
use std::time::Instant;

/// One sweep of the indeterminate segment, in seconds.
const SWEEP_SECS: f32 = 1.6;

/// A progress value shown with an ease-out glide towards the reported one; it never goes backwards.
#[derive(Clone, Copy, Debug, Default)]
pub struct Glide {
    from: f32,
    to: f32,
    start: Option<Instant>,
}

impl Glide {
    /// A new reported value (lower values than the one shown are ignored: progress never moves backwards).
    pub fn set(&mut self, target: f32, now: Instant) {
        let current = self.value(now);
        let target = target.clamp(0.0, 1.0).max(current);
        if (target - self.to).abs() < 1e-4 {
            return;
        }
        self.from = current;
        self.to = target;
        self.start = Some(now);
    }

    /// Starts again at zero (the bar was hidden).
    pub fn reset(&mut self) {
        *self = Glide::default();
    }

    fn value(&self, now: Instant) -> f32 {
        let Some(start) = self.start else { return self.to };
        let t = now.saturating_duration_since(start).as_secs_f32() / m::MOTION_MOVE;
        if t >= 1.0 {
            return self.to;
        }
        let eased = 1.0 - (1.0 - t).powi(3);
        self.from + (self.to - self.from) * eased
    }

    /// The value to draw now; with reduced motion the reported value at once.
    pub fn shown(&self, now: Instant, reduced_motion: bool) -> f32 {
        if reduced_motion { self.to } else { self.value(now) }
    }

    pub fn is_animating(&self, now: Instant, reduced_motion: bool) -> bool {
        !reduced_motion && self.start.is_some_and(|s| now.saturating_duration_since(s).as_secs_f32() < m::MOTION_MOVE)
    }
}

thread_local! {
    /// A bar painted this frame still moves (the window asks for the next frame, [`take_frame_request`]).
    static MOVING: Cell<bool> = const { Cell::new(false) };
}

/// Whether a bar painted since the last call still moves; the window then requests the next frame
/// (`anim::request_frame`, which keeps the low frame rate without a graphics card).
pub fn take_frame_request() -> bool {
    MOVING.replace(false)
}

/// A progress bar of `height` filling its parent's width; while it moves, [`take_frame_request`] says so.
pub fn bar(glide: &Glide, indeterminate: bool, height: f32, p: &Palette, reduced: bool) -> Div {
    bar_in(glide, indeterminate, height, p.accent, p, reduced)
}

/// [`bar`] filled with `fill` (gray while paused).
pub fn bar_in(glide: &Glide, indeterminate: bool, height: f32, fill: Rgba, p: &Palette, reduced: bool) -> Div {
    let track = div().relative().w_full().h(px(height)).rounded(px(height / 2.0)).overflow_hidden().bg(p.divider);
    let now = Instant::now();
    if indeterminate {
        if reduced {
            return track;
        }
        static EPOCH: OnceLock<Instant> = OnceLock::new();
        let t = (now.saturating_duration_since(*EPOCH.get_or_init(Instant::now)).as_secs_f32() / SWEEP_SECS).fract();
        MOVING.set(true);
        let segment = div().absolute().top_0().h_full().w(relative(0.3)).left(relative(-0.3 + t * 1.3));
        return track.child(segment.rounded(px(height / 2.0)).bg(fill));
    }
    if glide.is_animating(now, reduced) {
        MOVING.set(true);
    }
    let fraction = glide.shown(now, reduced).clamp(0.0, 1.0);
    track.child(div().h_full().w(relative(fraction)).rounded(px(height / 2.0)).bg(fill))
}

#[cfg(test)]
mod tests {
    use super::Glide;
    use std::time::{Duration, Instant};

    #[test]
    fn never_moves_backwards() {
        let now = Instant::now();
        let mut g = Glide::default();
        g.set(0.5, now);
        let later = now + Duration::from_secs(1);
        g.set(0.2, later);
        assert_eq!(g.shown(later, false), 0.5);
        g.set(0.8, later);
        assert!(g.shown(later + Duration::from_secs(1), false) > 0.79);
    }
}
