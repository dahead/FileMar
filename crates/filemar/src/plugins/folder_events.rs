//! Folder events for the plugins, collected per folder in one place: every list showing a folder reports its
//! events here (`list/plugin_view.rs`), however many lists show it. A folder shown or refreshed is told at once.
//! A folder that changes is told at once when it was last told at least [`CHANGE_INTERVAL`] ago; the changes within
//! the interval are told once, when it ends. The watcher reports a folder that keeps changing (a download, a build)
//! twice a second, and a plugin reads the whole folder for every event (`git status`, the tags of every item).

use crate::shared::Shared;
use filemar_plugin_api::abi::{EVENT_FOLDER, FOLDER_CHANGED};
use gpui::{App, Global};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A changing folder is told to the plugins at most this often.
pub const CHANGE_INTERVAL: Duration = Duration::from_secs(2);

/// A folder told lately: when, and whether a change waits for the end of the interval.
struct Told {
    at: Instant,
    waiting: bool,
}

/// What [`Collector::event`] decided.
#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    /// Tell the plugins now.
    Now,
    /// Merged into the change told at the end of the folder's interval.
    Waits,
}

#[derive(Default)]
pub struct Collector {
    told: HashMap<PathBuf, Told>,
}

impl Collector {
    /// An event (`reason`: `FOLDER_*`) of `folder`. Forgets the folders told more than an interval ago with nothing
    /// waiting, so only the folders of the last seconds are kept.
    pub fn event(&mut self, folder: &Path, reason: u32, now: Instant) -> Decision {
        self.told.retain(|_, t| t.waiting || now < t.at + CHANGE_INTERVAL);
        match self.told.get_mut(folder) {
            Some(told) if reason == FOLDER_CHANGED && now < told.at + CHANGE_INTERVAL => {
                told.waiting = true;
                Decision::Waits
            }
            // Shown or refreshed: the plugins read the folder now, which covers a change that waits.
            Some(told) => {
                *told = Told { at: now, waiting: false };
                Decision::Now
            }
            None => {
                self.told.insert(folder.to_owned(), Told { at: now, waiting: false });
                Decision::Now
            }
        }
    }

    /// The folders whose waiting change is due now; forgets folders told more than an interval ago.
    pub fn due(&mut self, now: Instant) -> Vec<PathBuf> {
        let mut due = Vec::new();
        self.told.retain(|folder, told| {
            if now < told.at + CHANGE_INTERVAL {
                return true;
            }
            if !told.waiting {
                return false;
            }
            due.push(folder.clone());
            *told = Told { at: now, waiting: false };
            true
        });
        due
    }

    /// When the next waiting change is due.
    pub fn next_due(&self) -> Option<Instant> {
        self.told.values().filter(|t| t.waiting).map(|t| t.at + CHANGE_INTERVAL).min()
    }
}

/// The collector of this process, with the timer that tells the waiting changes. A global nobody observes, so
/// changing it wakes nothing.
#[derive(Default)]
struct FolderEvents {
    collector: Collector,
    timer: bool,
}

impl Global for FolderEvents {}

/// A list showing `folder` (a real folder) had an event; the plugins that subscribed to folder events hear it.
pub fn event(folder: &Path, reason: u32, cx: &mut App) {
    if Shared::get(cx).plugins.view.subscribers(EVENT_FOLDER).next().is_none() {
        return;
    }
    let now = Instant::now();
    let decision = cx.default_global::<FolderEvents>().collector.event(folder, reason, now);
    match decision {
        Decision::Now => Shared::get(cx).plugins.folder_event(folder, reason),
        Decision::Waits => start_timer(cx),
    }
}

/// Tells the waiting changes when they are due, until none waits.
fn start_timer(cx: &mut App) {
    let events = cx.global_mut::<FolderEvents>();
    if events.timer {
        return;
    }
    events.timer = true;
    cx.spawn(async move |cx| {
        loop {
            let next = cx.update(|cx| cx.global::<FolderEvents>().collector.next_due());
            let Some(next) = next else { break };
            cx.background_executor().timer(next.saturating_duration_since(Instant::now())).await;
            cx.update(|cx| {
                let due = cx.global_mut::<FolderEvents>().collector.due(Instant::now());
                let plugins = &Shared::get(cx).plugins;
                for folder in due {
                    plugins.folder_event(&folder, FOLDER_CHANGED);
                }
            });
        }
        cx.update(|cx| cx.global_mut::<FolderEvents>().timer = false);
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;
    use filemar_plugin_api::abi::{FOLDER_REFRESHED, FOLDER_SHOWN};

    #[test]
    fn a_folder_that_keeps_changing_is_told_once_per_interval() {
        let (mut c, t0, a) = (Collector::default(), Instant::now(), Path::new("/a"));
        assert_eq!(c.event(a, FOLDER_SHOWN, t0), Decision::Now);
        // Two lists show the folder; the watcher reports it every half second.
        for i in 0..8 {
            let t = t0 + Duration::from_millis(250 * i);
            assert_eq!(c.event(a, FOLDER_CHANGED, t), Decision::Waits);
            assert_eq!(c.event(a, FOLDER_CHANGED, t), Decision::Waits);
        }
        assert_eq!(c.next_due(), Some(t0 + CHANGE_INTERVAL));
        assert!(c.due(t0 + CHANGE_INTERVAL / 2).is_empty());
        let t1 = t0 + CHANGE_INTERVAL;
        assert_eq!(c.due(t1), vec![PathBuf::from("/a")]);
        assert_eq!(c.next_due(), None);
        // Quiet for an interval: the folder is forgotten, its next change is told at once.
        assert!(c.due(t1 + CHANGE_INTERVAL).is_empty());
        assert!(c.told.is_empty());
        assert_eq!(c.event(a, FOLDER_CHANGED, t1 + CHANGE_INTERVAL), Decision::Now);
    }

    #[test]
    fn shown_and_refreshed_go_at_once_and_take_a_waiting_change_along() {
        let (mut c, t0) = (Collector::default(), Instant::now());
        let (a, b) = (Path::new("/a"), Path::new("/b"));
        assert_eq!(c.event(a, FOLDER_CHANGED, t0), Decision::Now);
        assert_eq!(c.event(b, FOLDER_CHANGED, t0), Decision::Now);
        assert_eq!(c.event(a, FOLDER_CHANGED, t0 + Duration::from_millis(100)), Decision::Waits);
        assert_eq!(c.event(b, FOLDER_CHANGED, t0 + Duration::from_millis(100)), Decision::Waits);
        let t1 = t0 + Duration::from_millis(500);
        assert_eq!(c.event(a, FOLDER_REFRESHED, t1), Decision::Now);
        assert_eq!(c.event(a, FOLDER_SHOWN, t1), Decision::Now);
        assert_eq!(c.due(t0 + CHANGE_INTERVAL), vec![PathBuf::from("/b")]);
        assert_eq!(c.next_due(), None);
    }

    #[test]
    fn folders_told_long_ago_are_forgotten_without_a_timer() {
        let (mut c, t0) = (Collector::default(), Instant::now());
        for i in 0..100 {
            c.event(Path::new(&format!("/f{i}")), FOLDER_SHOWN, t0);
        }
        c.event(Path::new("/new"), FOLDER_SHOWN, t0 + CHANGE_INTERVAL);
        assert_eq!(c.told.len(), 1);
    }
}
