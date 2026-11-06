//! Time-based, interruptible animation of one value (`filemar-ui` §4): a new target starts from the current value,
//! so retargeting never jumps. Ease-out (decelerating), duration from `theme::metrics`; a zero duration (reduced
//! motion) jumps to the target at once.

#[derive(Clone, Copy, Debug)]
pub struct Anim {
    from: f32,
    to: f32,
    /// `egui::InputState::time` when the current move started.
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
