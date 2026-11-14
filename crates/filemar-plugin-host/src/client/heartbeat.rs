//! The heartbeat on filemar's side. While the host owes an answer, the supervisor pings it every interval; the
//! pong names the plugins that run a call without a sign of life. A plugin – or the host as a whole – that leaves
//! as many requests in a row unanswered as the configuration allows is reported once
//! ([`HostEvent::NotResponding`]): the user waits on (the question comes again after as many more) or gives up
//! (the host is ended and started again without the plugin). Nothing is ended by a clock.

use super::supervisor::Supervisor;
use super::{HostEvent, LossCause};
use crate::protocol::{PluginKey, ToHost};
use std::time::Instant;

/// How one side answers the heartbeat.
#[derive(Default)]
pub struct Beat {
    /// Requests in a row without an answer.
    pub missed: u32,
    /// Misses the user already agreed to wait out.
    waited: u32,
    /// The user is being asked.
    asked: bool,
}

impl Beat {
    /// Takes the newest count of misses; `Some(true)`: ask the user now, `Some(false)`: the question is void.
    fn take(&mut self, missed: u32, limit: u32) -> Option<bool> {
        self.missed = missed;
        if missed == 0 {
            self.waited = 0;
            return std::mem::take(&mut self.asked).then_some(false);
        }
        let ask = !self.asked && missed >= self.waited + limit.max(1);
        self.asked |= ask;
        ask.then_some(true)
    }

    /// The user waits on.
    fn wait(&mut self) {
        (self.waited, self.asked) = (self.missed, false);
    }

    /// Whether a ping is still needed to learn that it answers again.
    fn open(&self) -> bool {
        self.missed > 0 || self.asked
    }
}

/// The pings of one run of the host.
#[derive(Default)]
pub struct Pings {
    seq: u64,
    /// The last ping has no pong yet.
    unanswered: bool,
    /// When the next one goes out (`None`: none is needed).
    next: Option<Instant>,
}

impl<F: FnMut(HostEvent)> Supervisor<F> {
    /// When the supervisor has to act on its own: the host's hello is due, or the next ping.
    pub(super) fn next_wake(&mut self) -> Option<Instant> {
        let interval = self.config.heartbeat.interval;
        let live = self.live.as_mut()?;
        if !live.greeted() {
            return Some(live.hello_by);
        }
        let needed = !live.pending.is_empty() || live.beat.open() || live.plugins.values().any(|s| s.beat.open());
        if !needed {
            live.pings.next = None;
            return None;
        }
        Some(*live.pings.next.get_or_insert_with(|| Instant::now() + interval))
    }

    /// The time of [`Supervisor::next_wake`] came.
    pub(super) fn tick(&mut self) {
        let (interval, limit) = (self.config.heartbeat.interval, self.config.heartbeat.misses);
        let Some(live) = &mut self.live else { return };
        let now = Instant::now();
        if !live.greeted() {
            if live.hello_by <= now {
                // It never connected: nobody is to blame.
                self.lose(LossCause::Hang, Some(Vec::new()));
            }
            return;
        }
        if live.pings.next.is_none_or(|next| next > now) {
            return;
        }
        live.pings.next = Some(now + interval);
        let missed = if live.pings.unanswered { live.beat.missed + 1 } else { 0 };
        let ask = live.beat.take(missed, limit);
        live.pings.seq += 1;
        live.pings.unanswered = true;
        let seq = live.pings.seq;
        self.send_all(&[ToHost::Ping { seq }]);
        self.report(None, ask);
    }

    /// The host answered a ping: it is alive, and `silent` are the plugins that are not.
    pub(super) fn pong(&mut self, silent: &[(PluginKey, u32)]) {
        let limit = self.config.heartbeat.misses;
        let Some(live) = &mut self.live else { return };
        live.pings.unanswered = false;
        let mut reports = vec![(None, live.beat.take(0, limit))];
        for (&key, slot) in &mut live.plugins {
            let missed = silent.iter().find(|(plugin, _)| *plugin == key).map_or(0, |&(_, missed)| missed);
            reports.push((Some(key), slot.beat.take(missed, limit)));
        }
        for (key, ask) in reports {
            self.report(key, ask);
        }
    }

    /// Tells filemar that `key` (`None`: the host) stopped or started answering; the provider calls waiting for
    /// one that stopped end without an answer.
    fn report(&mut self, key: Option<PluginKey>, ask: Option<bool>) {
        let Some(ask) = ask else { return };
        let plugin = match key {
            Some(key) => match self.live.as_ref().and_then(|live| live.id_of(key)) {
                Some(id) => Some(id),
                None => return,
            },
            None => None,
        };
        if ask {
            self.waiting.retain(|_, (of, _)| key.is_some_and(|key| key != *of));
            self.emit(HostEvent::NotResponding { plugin });
        } else {
            self.emit(HostEvent::Responding { plugin });
        }
    }

    /// Whether the plugin `key` and the host answer the heartbeat (a provider call may wait for them).
    pub(super) fn responds(&self, key: PluginKey) -> bool {
        let limit = self.config.heartbeat.misses.max(1);
        self.live.as_ref().is_none_or(|live| {
            live.beat.missed < limit && live.plugins.get(&key).is_none_or(|slot| slot.beat.missed < limit)
        })
    }

    /// The user's answer about `plugin` (`None`: the host): wait on, or give up.
    pub(super) fn decide(&mut self, plugin: Option<&str>, wait: bool) {
        let Some(live) = &mut self.live else { return };
        let key = plugin.map(|id| live.key_of(id));
        let beat = match key {
            None => &mut live.beat,
            Some(Some(key)) => match live.plugins.get_mut(&key) {
                Some(slot) => &mut slot.beat,
                None => return,
            },
            Some(None) => return,
        };
        if !beat.open() {
            // It answered in the meantime.
            return;
        }
        if wait {
            beat.wait();
        } else {
            self.lose(LossCause::Hang, Some(key.flatten().into_iter().collect()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_user_is_asked_once_per_limit_and_told_when_it_answers_again() {
        let mut beat = Beat::default();
        let taken: Vec<Option<bool>> = (1..=7).map(|missed| beat.take(missed, 5)).collect();
        assert_eq!(taken, [None, None, None, None, Some(true), None, None]);
        beat.wait();
        let taken: Vec<Option<bool>> = (8..=12).map(|missed| beat.take(missed, 5)).collect();
        assert_eq!(taken, [None, None, None, None, Some(true)], "asked again after as many more");
        assert_eq!(beat.take(0, 5), Some(false));
        assert_eq!(beat.take(0, 5), None);
        assert!(!beat.open());
        assert_eq!((1..=4).filter_map(|missed| beat.take(missed, 5)).count(), 0);
        assert_eq!(beat.take(0, 5), None, "nobody was asked: nothing to take back");
    }
}
