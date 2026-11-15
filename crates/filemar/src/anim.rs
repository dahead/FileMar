//! Time-based, interruptible animation of one value (`filemar-ui` §4): a new target starts from the current value,
//! so retargeting never jumps. Ease-out (decelerating), duration from `theme::metrics`; a zero duration (reduced
//! motion) jumps to the target at once. Times are seconds since the process start ([`now`]).

use crate::shared::Shared;
use crate::theme::metrics;
use filemar_core::settings::{ReduceMotion, Settings};
use gpui::{App, EntityId, Window, WindowId};
use std::cell::RefCell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

mod looping;
pub use looping::{frames_asked, looping};

/// Seconds since the first call (the animation clock of every window).
pub fn now() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

/// The duration of a functional animation, or zero with "Reduce motion: On".
pub fn duration(base: f32, settings: &Settings) -> f32 {
    if settings.reduce_motion == ReduceMotion::On { 0.0 } else { base }
}

/// Whether the windows render on a software adapter (WARP, llvmpipe): read once from the first window's GPU.
static SOFTWARE: AtomicBool = AtomicBool::new(false);
static PROBED: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// Views (in their windows) with a delayed frame pending (low frame rate), so a frame asks for at most one.
    static PENDING: RefCell<Vec<(WindowId, EntityId)>> = const { RefCell::new(Vec::new()) };
}

/// Reads the adapter of `window` once per process (every window shares GPUI's one GPU context).
pub fn probe_renderer(window: &Window) {
    if !PROBED.swap(true, Ordering::Relaxed)
        && let Some(specs) = window.gpu_specs()
    {
        SOFTWARE.store(specs.is_software_emulated, Ordering::Relaxed);
    }
}

/// Whether rendering runs without a graphics card.
pub fn software_rendering() -> bool {
    SOFTWARE.load(Ordering::Relaxed)
}

/// "Reduce motion: Automatic" without a graphics card: functional animations run at 20 frames per second.
fn low_frame_rate(settings: &Settings) -> bool {
    settings.reduce_motion == ReduceMotion::Automatic && software_rendering()
}

/// Whether decorative transitions (quick look growing, the operations panel fading) are skipped: with "Reduce
/// motion: On", and with "Automatic" without a graphics card.
pub fn transitions_off(settings: &Settings) -> bool {
    settings.reduce_motion == ReduceMotion::On || low_frame_rate(settings)
}

/// How [`request_frame`] asked for the next frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ask {
    /// At the full frame rate.
    AtOnce,
    /// After [`metrics::LOW_FRAME_RATE_INTERVAL`] (low frame rate).
    Delayed,
    /// A delayed frame of this view was already pending.
    Pending,
}

/// Asks for the next frame of an animation (call while painting): at once, or after
/// [`metrics::LOW_FRAME_RATE_INTERVAL`] at the low frame rate. Animations are time based, so they keep their
/// duration and only show fewer steps. Like GPUI's own request, the next frame renders the view being painted
/// again (not every view of the window).
pub fn request_frame(window: &mut Window, cx: &mut App) -> Ask {
    if !low_frame_rate(&Shared::get(cx).settings) {
        window.request_animation_frame();
        return Ask::AtOnce;
    }
    let key = (window.window_handle().window_id(), window.current_view());
    let first = PENDING.with_borrow_mut(|p| {
        !p.contains(&key) && {
            p.push(key);
            true
        }
    });
    if !first {
        return Ask::Pending;
    }
    window
        .spawn(cx, async move |cx| {
            cx.background_executor().timer(metrics::LOW_FRAME_RATE_INTERVAL).await;
            PENDING.with_borrow_mut(|p| p.retain(|k| *k != key));
            let _ = cx.update(|_, cx| cx.notify(key.1));
        })
        .detach();
    Ask::Delayed
}

#[derive(Clone, Copy, Debug)]
pub struct Anim {
    from: f32,
    to: f32,
    /// [`now`] when the current move started.
    start: f64,
}

impl Default for Anim {
    /// At rest at 0 (closed).
    fn default() -> Self {
        Self::new(0.0)
    }
}

impl Anim {
    pub fn new(value: f32) -> Self {
        Self { from: value, to: value, start: 0.0 }
    }

    /// The value at time `now`.
    pub fn get(&self, now: f64, duration: f32) -> f32 {
        let t = self.progress(now, duration);
        if t >= 1.0 {
            return self.to;
        }
        let eased = 1.0 - (1.0 - t).powi(3);
        self.from + (self.to - self.from) * eased
    }

    /// The value it is moving to.
    pub fn target(&self) -> f32 {
        self.to
    }

    /// Moves towards `to`, starting from where the value is now.
    pub fn set(&mut self, to: f32, now: f64, duration: f32) {
        if (to - self.to).abs() < 0.01 {
            return;
        }
        self.from = self.get(now, duration);
        self.to = to;
        self.start = now;
        if duration <= 0.0 {
            self.from = to;
        }
    }

    /// Jumps to `value`.
    pub fn snap(&mut self, value: f32) {
        *self = Self::new(value);
    }

    pub fn is_moving(&self, now: f64, duration: f32) -> bool {
        self.from != self.to && self.progress(now, duration) < 1.0
    }

    fn progress(&self, now: f64, duration: f32) -> f32 {
        if duration <= 0.0 {
            return 1.0;
        }
        (((now - self.start) as f32) / duration).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::Anim;

    #[test]
    fn retargeting_starts_from_the_current_value() {
        let mut a = Anim::new(0.0);
        a.set(100.0, 0.0, 1.0);
        let mid = a.get(0.5, 1.0);
        a.set(0.0, 0.5, 1.0);
        assert!((a.get(0.5, 1.0) - mid).abs() < 0.001);
    }

    #[test]
    fn zero_duration_jumps() {
        let mut a = Anim::new(0.0);
        a.set(10.0, 0.0, 0.0);
        assert_eq!(a.get(0.0, 0.0), 10.0);
        assert!(!a.is_moving(0.0, 0.0));
    }
}
