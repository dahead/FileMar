//! The heartbeat of one plugin. filemar asks while calls are open ([`crate::protocol::ToHost::Ping`]); a plugin
//! answers a request by having called a host function since the last one (`beat` does nothing else), by not
//! running a call at all, or by waiting in the host's code for filemar. A call may take as long as it likes: only
//! a thread that stays in the plugin's code without a sign of life counts as silent.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

#[derive(Default)]
pub struct Pulse {
    /// Signs of life: host functions called, calls begun and ended.
    beats: AtomicU64,
    /// The plugin's thread loads the plugin or runs one of its calls.
    busy: AtomicBool,
    /// Waits of the plugin's thread in the host's code (for filemar's answer to a query).
    hosted: AtomicU32,
    /// [`Pulse::beats`] at the last request.
    seen: AtomicU64,
    /// Requests in a row without an answer.
    missed: AtomicU32,
}

impl Pulse {
    /// A sign of life.
    pub fn beat(&self) {
        self.beats.fetch_add(1, Ordering::Relaxed);
    }

    /// The plugin's thread enters (`true`) or leaves the plugin's code.
    pub fn busy(&self, busy: bool) {
        self.busy.store(busy, Ordering::Relaxed);
        self.beat();
    }

    /// The plugin's thread waits in the host's code until the guard is dropped.
    pub fn hosted(&self) -> Hosted<'_> {
        self.hosted.fetch_add(1, Ordering::Relaxed);
        Hosted(self)
    }

    /// One request: how many requests in a row the plugin has left unanswered (0: it answered this one). Called
    /// from one thread.
    pub fn asked(&self) -> u32 {
        let beats = self.beats.load(Ordering::Relaxed);
        let moved = self.seen.swap(beats, Ordering::Relaxed) != beats;
        if moved || !self.busy.load(Ordering::Relaxed) || self.hosted.load(Ordering::Relaxed) > 0 {
            self.missed.store(0, Ordering::Relaxed);
            return 0;
        }
        self.missed.fetch_add(1, Ordering::Relaxed) + 1
    }
}

/// See [`Pulse::hosted`].
pub struct Hosted<'a>(&'a Pulse);

impl Drop for Hosted<'_> {
    fn drop(&mut self) {
        self.0.hosted.fetch_sub(1, Ordering::Relaxed);
        self.0.beat();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_call_without_a_sign_of_life_is_silent() {
        let pulse = Pulse::default();
        assert_eq!(pulse.asked(), 0, "no call runs");
        pulse.busy(true);
        assert_eq!(pulse.asked(), 0, "the call began since the last request");
        assert_eq!((pulse.asked(), pulse.asked()), (1, 2));
        pulse.beat();
        assert_eq!((pulse.asked(), pulse.asked()), (0, 1));
        let waiting = pulse.hosted();
        assert_eq!((pulse.asked(), pulse.asked()), (0, 0), "waiting for filemar");
        drop(waiting);
        assert_eq!((pulse.asked(), pulse.asked()), (0, 1));
        // Short calls one after the other: each end is a sign of life.
        pulse.busy(false);
        pulse.busy(true);
        assert_eq!(pulse.asked(), 0);
        pulse.busy(false);
        assert_eq!((pulse.asked(), pulse.asked()), (0, 0));
    }
}
