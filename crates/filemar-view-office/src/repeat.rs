//! Sounds of a movement that goes on ([`Repeat`]): they are heard again and again, but not with every step of it.

use std::time::{Duration, Instant};

/// When something was last heard; `None`: not yet.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Repeat(Option<Instant>);

impl Repeat {
    /// Whether it is heard now, which it is if the last time is at least `pause` ago.
    pub(crate) fn is_due(&mut self, pause: Duration) -> bool {
        let now = Instant::now();
        let is_due = self.0.is_none_or(|last| now.saturating_duration_since(last) >= pause);
        if is_due {
            self.0 = Some(now);
        }
        is_due
    }
}
