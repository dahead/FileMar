//! Time-based, interruptible animation of one value (`filemar-ui` §4): a new target starts from the current value,
//! so retargeting never jumps. Ease-out (decelerating), duration from `theme::metrics`; a zero duration (reduced
//! motion) jumps to the target at once. Times are seconds since the process start ([`now`]).

use std::sync::OnceLock;
use std::time::Instant;

/// Seconds since the first call (the animation clock of every window).
pub fn now() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

/// The duration of a functional animation, or zero with "Reduce motion: On".
pub fn duration(base: f32, settings: &filemar_core::settings::Settings) -> f32 {
    if settings.reduce_motion == filemar_core::settings::ReduceMotion::On { 0.0 } else { base }
}

#[derive(Clone, Copy, Debug)]
pub struct Anim {
    from: f32,
    to: f32,
    /// [`now`] when the current move started.
    start: f64,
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
