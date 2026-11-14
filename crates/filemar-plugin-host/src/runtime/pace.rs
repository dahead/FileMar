//! Paces the messages a plugin may send as fast as it likes but that only show its newest state: progress updates
//! (per progress card), the progress of jobs (per job) and status bar item texts (per item). The first goes out at once; those that follow within
//! [`INTERVAL`] are merged, and the newest goes out when the interval ends – so filemar redraws for them at most
//! ten times a second, and the last state always arrives. Runs in the host's writer thread ([`super::spawn_writer`]).

use crate::protocol::{Action, FromHost, PluginKey};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// At most one paced message per progress card or status bar item in this time.
pub const INTERVAL: Duration = Duration::from_millis(100);

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum Key {
    Progress(PluginKey, u64),
    Status(PluginKey, String),
    Job(PluginKey, u64),
}

/// A key's state: when its last message went out, and the newest one waiting for the end of the interval.
struct Slot {
    sent: Instant,
    waiting: Option<FromHost>,
}

#[derive(Default)]
pub struct Pacer {
    slots: HashMap<Key, Slot>,
}

fn key_of(message: &FromHost) -> Option<Key> {
    match message {
        FromHost::Act { plugin, action: Action::ProgressUpdate { id, .. } } => Some(Key::Progress(*plugin, *id)),
        FromHost::Act { plugin, action: Action::StatusItem { id, .. } } => Some(Key::Status(*plugin, id.clone())),
        FromHost::JobProgress { plugin, job, .. } => Some(Key::Job(*plugin, *job)),
        _ => None,
    }
}

/// `newer` replaces `older`; a progress update without text keeps the older one's (empty text: unchanged).
fn merge(older: FromHost, mut newer: FromHost) -> FromHost {
    if let (
        FromHost::Act { action: Action::ProgressUpdate { text: old, .. }, .. },
        FromHost::Act { action: Action::ProgressUpdate { text: new, .. }, .. },
    ) = (older, &mut newer)
        && new.is_empty()
    {
        *new = old;
    }
    newer
}

impl Pacer {
    /// Takes the next message; appends what goes out now to `out`, in order.
    pub fn take(&mut self, message: FromHost, now: Instant, out: &mut Vec<FromHost>) {
        if let Some(key) = key_of(&message) {
            match self.slots.get_mut(&key) {
                Some(slot) if now < slot.sent + INTERVAL => {
                    slot.waiting = Some(match slot.waiting.take() {
                        Some(older) => merge(older, message),
                        None => message,
                    });
                }
                _ => {
                    self.slots.insert(key, Slot { sent: now, waiting: None });
                    out.push(message);
                }
            }
            return;
        }
        match &message {
            // The card is gone: what waits for it is not shown any more.
            FromHost::Act { plugin, action: Action::ProgressEnd(id) } => {
                self.slots.remove(&Key::Progress(*plugin, *id));
            }
            // The job's answer overtakes no progress, and progress of an ended job is not shown any more.
            FromHost::JobAnswer { plugin, job, done, .. } => {
                let key = Key::Job(*plugin, *job);
                if *done {
                    self.slots.remove(&key);
                } else if let Some(slot) = self.slots.get_mut(&key) {
                    out.extend(slot.waiting.take());
                }
            }
            // Its items may be withdrawn or registered again: what waits goes out first, in its place.
            FromHost::Contribute { plugin, .. } | FromHost::Withdraw { plugin, .. } | FromHost::Unloaded { plugin } => {
                let plugin = *plugin;
                let mine =
                    |k: &Key| matches!(k, Key::Progress(p, _) | Key::Status(p, _) | Key::Job(p, _) if *p == plugin);
                self.slots.retain(|k, slot| {
                    if mine(k) {
                        out.extend(slot.waiting.take());
                        false
                    } else {
                        true
                    }
                });
            }
            _ => {}
        }
        out.push(message);
    }

    /// Appends the waiting messages whose interval ended to `out`; forgets keys that stayed quiet for an interval.
    pub fn due(&mut self, now: Instant, out: &mut Vec<FromHost>) {
        self.slots.retain(|_, slot| {
            if now < slot.sent + INTERVAL {
                return true;
            }
            match slot.waiting.take() {
                Some(message) => {
                    out.push(message);
                    slot.sent = now;
                    true
                }
                None => false,
            }
        });
    }

    /// When the next waiting message is due.
    pub fn next_due(&self) -> Option<Instant> {
        self.slots.values().filter(|s| s.waiting.is_some()).map(|s| s.sent + INTERVAL).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn update(plugin: PluginKey, id: u64, fraction: f32, text: &str) -> FromHost {
        FromHost::Act { plugin, action: Action::ProgressUpdate { id, fraction, text: text.into() } }
    }

    fn status(plugin: PluginKey, id: &str, text: &str) -> FromHost {
        let action = Action::StatusItem { id: id.into(), text: text.into(), tooltip: String::new() };
        FromHost::Act { plugin, action }
    }

    fn log(text: &str) -> FromHost {
        FromHost::Log { plugin: 1, level: crate::protocol::LogLevel::Info, text: text.into() }
    }

    #[test]
    fn a_burst_of_progress_sends_the_first_and_then_the_newest() {
        let (mut pacer, mut out, t0) = (Pacer::default(), Vec::new(), Instant::now());
        for step in 0..1000 {
            pacer.take(update(1, 7, step as f32 / 1000.0, &format!("step {step}")), t0, &mut out);
        }
        assert_eq!(out, vec![update(1, 7, 0.0, "step 0")]);
        assert_eq!(pacer.next_due(), Some(t0 + INTERVAL));
        out.clear();
        pacer.due(t0 + INTERVAL / 2, &mut out);
        assert!(out.is_empty());
        pacer.due(t0 + INTERVAL, &mut out);
        assert_eq!(out, vec![update(1, 7, 0.999, "step 999")]);
        // Quiet for another interval: the key is forgotten, the next update goes out at once.
        out.clear();
        pacer.due(t0 + INTERVAL * 2, &mut out);
        assert!(out.is_empty() && pacer.slots.is_empty());
    }

    #[test]
    fn other_messages_pass_and_cards_and_items_are_paced_apart() {
        let (mut pacer, mut out, t0) = (Pacer::default(), Vec::new(), Instant::now());
        pacer.take(update(1, 7, 0.1, "a"), t0, &mut out);
        pacer.take(update(1, 8, 0.1, "b"), t0, &mut out);
        pacer.take(update(2, 7, 0.1, "c"), t0, &mut out);
        pacer.take(status(1, "s", "one"), t0, &mut out);
        pacer.take(status(1, "s", "two"), t0, &mut out);
        pacer.take(log("x"), t0, &mut out);
        pacer.take(log("y"), t0, &mut out);
        let expected = [update(1, 7, 0.1, "a"), update(1, 8, 0.1, "b"), update(2, 7, 0.1, "c"), status(1, "s", "one")];
        assert_eq!(out[..4], expected);
        assert_eq!(out[4..], [log("x"), log("y")]);
        out.clear();
        pacer.due(t0 + INTERVAL, &mut out);
        assert_eq!(out, vec![status(1, "s", "two")]);
    }

    #[test]
    fn empty_text_keeps_the_waiting_text_and_the_end_drops_what_waits() {
        let (mut pacer, mut out, t0) = (Pacer::default(), Vec::new(), Instant::now());
        pacer.take(update(1, 7, 0.1, "first"), t0, &mut out);
        pacer.take(update(1, 7, 0.2, "second"), t0, &mut out);
        pacer.take(update(1, 7, 0.3, ""), t0, &mut out);
        out.clear();
        pacer.due(t0 + INTERVAL, &mut out);
        assert_eq!(out, vec![update(1, 7, 0.3, "second")]);
        out.clear();
        pacer.take(update(1, 7, 0.4, "late"), t0 + INTERVAL, &mut out);
        let end = FromHost::Act { plugin: 1, action: Action::ProgressEnd(7) };
        pacer.take(end.clone(), t0 + INTERVAL, &mut out);
        assert_eq!(out, vec![end]);
        assert_eq!(pacer.next_due(), None);
    }

    #[test]
    fn a_withdrawal_sends_what_waits_first() {
        let (mut pacer, mut out, t0) = (Pacer::default(), Vec::new(), Instant::now());
        pacer.take(status(1, "s", "one"), t0, &mut out);
        pacer.take(status(1, "s", "two"), t0, &mut out);
        pacer.take(status(2, "s", "other"), t0, &mut out);
        pacer.take(status(2, "s", "other 2"), t0, &mut out);
        out.clear();
        let withdraw = FromHost::Withdraw { plugin: 1, ids: vec!["s".into()] };
        pacer.take(withdraw.clone(), t0, &mut out);
        assert_eq!(out, vec![status(1, "s", "two"), withdraw]);
        assert_eq!(pacer.next_due(), Some(t0 + INTERVAL));
    }
}
