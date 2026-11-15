//! The heartbeat on filemar's side. While a host process owes an answer, the supervisor pings it every interval;
//! the pong names the plugins that run a call without a sign of life. A plugin – or a process as a whole – that leaves
//! as many requests in a row unanswered as the configuration allows is reported once
//! ([`HostEvent::NotResponding`]): the user waits on (the question comes again after as many more) or gives up
//! (its process is ended and started again without the plugin). Nothing is ended by a clock.

use super::hosts::{HostKey, Live};
use super::supervisor::Supervisor;
use super::{HostEvent, LossCause};
use crate::protocol::{PluginKey, ToHost};
use std::time::{Duration, Instant};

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

    /// Whether the user is being asked about it.
    pub fn asked(&self) -> bool {
        self.asked
    }
}

/// The pings of one run of a host process.
#[derive(Default)]
pub struct Pings {
    seq: u64,
    /// The last ping has no pong yet.
    unanswered: bool,
    /// When the next one goes out (`None`: none is needed).
    next: Option<Instant>,
}

impl Live {
    /// When this process needs the supervisor: its hello is due, or its next ping (`None`: nothing is open).
    fn wake(&mut self, interval: Duration) -> Option<Instant> {
        if !self.greeted {
            return Some(self.hello_by);
        }
        let needed = !self.pending.is_empty() || self.beat.open() || self.plugins.values().any(|s| s.beat.open());
        if !needed {
            self.pings.next = None;
            return None;
        }
        Some(*self.pings.next.get_or_insert_with(|| Instant::now() + interval))
    }
}

impl<F: FnMut(HostEvent)> Supervisor<F> {
    /// When the supervisor has to act on its own: a process's hello is due, or its next ping.
    pub(super) fn next_wake(&mut self) -> Option<Instant> {
        let interval = self.config.heartbeat.interval;
        self.hosts.values_mut().filter_map(|host| host.live.as_mut()?.wake(interval)).min()
    }

    /// The time of [`Supervisor::next_wake`] came.
    pub(super) fn tick(&mut self) {
        let now = Instant::now();
        let due: Vec<HostKey> = self
            .lives()
            .filter(
                |(_, live)| if live.greeted { live.pings.next.is_some_and(|t| t <= now) } else { live.hello_by <= now },
            )
            .map(|(key, _)| key.clone())
            .collect();
        for host in due {
            self.tick_host(&host, now);
        }
    }

    fn tick_host(&mut self, host: &HostKey, now: Instant) {
        let (interval, limit) = (self.config.heartbeat.interval, self.config.heartbeat.misses);
        let Some(live) = self.live_mut(host) else { return };
        if !live.greeted {
            // It never connected: nobody is to blame.
            self.lose(host, LossCause::Hang, Some(Vec::new()));
            return;
        }
        live.pings.next = Some(now + interval);
        let missed = if live.pings.unanswered { live.beat.missed + 1 } else { 0 };
        let ask = live.beat.take(missed, limit);
        live.pings.seq += 1;
        live.pings.unanswered = true;
        let seq = live.pings.seq;
        self.send_to(host, &[ToHost::Ping { seq }]);
        self.report(host, None, ask);
    }

    /// The process of `host` answered a ping: it is alive, and `silent` are the plugins that are not.
    pub(super) fn pong(&mut self, host: &HostKey, silent: &[(PluginKey, u32)]) {
        let limit = self.config.heartbeat.misses;
        let Some(live) = self.live_mut(host) else { return };
        live.pings.unanswered = false;
        let mut reports = vec![(None, live.beat.take(0, limit))];
        for (&key, slot) in &mut live.plugins {
            let missed = silent.iter().find(|(plugin, _)| *plugin == key).map_or(0, |&(_, missed)| missed);
            reports.push((Some(key), slot.beat.take(missed, limit)));
        }
        for (key, ask) in reports {
            self.report(host, key, ask);
        }
    }

    /// Tells filemar that `key` (`None`: the process of `host`) stopped or started answering; the provider calls
    /// waiting for one that stopped end without an answer.
    fn report(&mut self, host: &HostKey, key: Option<PluginKey>, ask: Option<bool>) {
        let Some(ask) = ask else { return };
        let plugin = match key {
            Some(key) => match self.id_of(key) {
                Some(id) => Some(id),
                None => return,
            },
            None => host.speaker(),
        };
        if ask {
            let keys: Vec<PluginKey> =
                self.live_mut(host).map_or_else(Vec::new, |l| l.plugins.keys().copied().collect());
            // The process as a whole holds up every call to it; a plugin only its own.
            self.waiting.retain(|_, (of, _)| key.map_or(!keys.contains(of), |key| key != *of));
            self.emit(HostEvent::NotResponding { plugin });
        } else {
            self.emit(HostEvent::Responding { plugin });
        }
    }

    /// Whether the plugin `key` and its process answer the heartbeat (a provider call may wait for them).
    pub(super) fn responds(&self, key: PluginKey) -> bool {
        let limit = self.config.heartbeat.misses.max(1);
        self.lives()
            .find_map(|(_, live)| live.plugins.get(&key).map(|slot| (live, slot)))
            .is_none_or(|(live, slot)| live.beat.missed < limit && slot.beat.missed < limit)
    }

    /// The user's answer about `plugin` (`None`: the shared process): wait on, or give up.
    pub(super) fn decide(&mut self, plugin: Option<&str>, wait: bool) {
        let (host, key) = match plugin {
            None => (HostKey::Shared, None),
            Some(id) => match self.find(id) {
                Some((host, key)) => (host, Some(key)),
                None => return,
            },
        };
        let Some(live) = self.live_mut(&host) else { return };
        // In a process of its own, the plugin also speaks for the process.
        let own = matches!(host, HostKey::Own(_));
        let beat = match key.and_then(|key| live.plugins.get_mut(&key)) {
            Some(slot) if !own || slot.beat.open() => &mut slot.beat,
            _ => &mut live.beat,
        };
        if !beat.open() {
            // It answered in the meantime.
            return;
        }
        if wait {
            beat.wait();
        } else {
            self.lose(&host, LossCause::Hang, Some(key.into_iter().collect()));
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
