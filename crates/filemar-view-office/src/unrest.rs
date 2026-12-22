//! Whether the picture moves ([`Unrest`]). A large picture is drawn less sharp while it does, so that the movement stays
//! smooth, and once more in full sharpness when it has come to rest.

use gpui::space::Pace;

/// Something moved in the picture a moment ago.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Unrest {
    /// When (seconds of the animation clock) the picture counts as resting again; `None`: nothing has moved yet.
    ends: Option<f64>,
}

impl Unrest {
    /// So long (seconds) after the last movement the picture gets sharp. Between two steps of a slow hand it must not.
    const LASTS: f64 = 0.15;

    /// Much of the picture moves at `now`.
    pub(crate) fn stir(&mut self, now: f64) {
        self.ends = Some(now + Self::LASTS);
    }

    pub(crate) fn pace(self, now: f64) -> Pace {
        if self.ends.is_some_and(|ends| now < ends) { Pace::Moving } else { Pace::Still }
    }
}
