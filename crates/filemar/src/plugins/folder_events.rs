//! Folder events for the plugins, collected per folder in one place: every list showing a folder reports its
//! events here (`list/plugin_view.rs`), however many lists show it. A folder shown or refreshed is told at once.
//! A folder that changes is told at once when it was last told at least [`CHANGE_INTERVAL`] ago; the changes within
//! the interval are told once, when it ends, with the names of every item that changed meanwhile (API 0.6). The
//! watcher reports a folder that keeps changing (a download, a build) twice a second, and a plugin reads the folder
//! for every event (`git status`; the tags of the changed items, or of every item when the names are not known).

use crate::shared::Shared;
use filemar_plugin_api::abi::{EVENT_FOLDER, EVENT_PATHS_MAX, FOLDER_CHANGED};
use gpui::{App, Global};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A changing folder is told to the plugins at most this often.
pub const CHANGE_INTERVAL: Duration = Duration::from_secs(2);

/// What changed in a folder: the items of these names, or anything (not known, or more than the API lists).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Changed {
    Names(BTreeSet<String>),
    Any,
}

impl Changed {
    /// The names of `items` (watcher changes, by name); `Any` when one is not UTF-8 or there are too many.
    pub fn of<'a>(items: impl IntoIterator<Item = &'a std::ffi::OsStr>) -> Changed {
        let mut changed = Changed::Names(BTreeSet::new());
        for name in items {
            match name.to_str() {
                Some(name) => changed.add(name),
                None => return Changed::Any,
            }
        }
        changed
    }

    fn add(&mut self, name: &str) {
        if let Changed::Names(names) = self {
            if names.len() == EVENT_PATHS_MAX && !names.contains(name) {
                *self = Changed::Any;
            } else {
                names.insert(name.to_owned());
            }
        }
    }

    fn merge(&mut self, other: Changed) {
        match other {
            Changed::Names(names) => names.iter().for_each(|n| self.add(n)),
            Changed::Any => *self = Changed::Any,
        }
    }

    /// What the event carries: the names, or none for "read the whole folder".
    pub fn into_names(self) -> Vec<String> {
        match self {
            Changed::Names(names) => names.into_iter().collect(),
            Changed::Any => Vec::new(),
        }
    }
}

/// A folder told lately: when, and the change that waits for the end of the interval.
struct Told {
    at: Instant,
    waiting: Option<Changed>,
}

/// What [`Collector::event`] decided.
#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    /// Tell the plugins now, with these names of changed items (empty: read the whole folder).
    Now(Vec<String>),
    /// Merged into the change told at the end of the folder's interval.
    Waits,
}

#[derive(Default)]
pub struct Collector {
    told: HashMap<PathBuf, Told>,
}

impl Collector {
    /// An event (`reason`: `FOLDER_*`; `changed`: what changed, for `FOLDER_CHANGED`) of `folder`. Forgets the
    /// folders told more than an interval ago with nothing waiting, so only the folders of the last seconds are kept.
    pub fn event(&mut self, folder: &Path, reason: u32, changed: Changed, now: Instant) -> Decision {
        self.told.retain(|_, t| t.waiting.is_some() || now < t.at + CHANGE_INTERVAL);
        let told = Told { at: now, waiting: None };
        match self.told.get_mut(folder) {
            Some(told) if reason == FOLDER_CHANGED && now < told.at + CHANGE_INTERVAL => {
                match &mut told.waiting {
                    Some(waiting) => waiting.merge(changed),
                    None => told.waiting = Some(changed),
                }
                Decision::Waits
            }
            // Shown or refreshed: the plugins read the folder now, which covers a change that waits.
            Some(old) => {
                *old = told;
                Decision::Now(Self::names(reason, changed))
            }
            None => {
                self.told.insert(folder.to_owned(), told);
                Decision::Now(Self::names(reason, changed))
            }
        }
    }

    /// The names an event of `reason` carries: none when a list shows or refreshes the folder.
    fn names(reason: u32, changed: Changed) -> Vec<String> {
        if reason == FOLDER_CHANGED { changed.into_names() } else { Vec::new() }
    }

    /// The folders whose waiting change is due now, with the names of the changed items; forgets folders told more
    /// than an interval ago.
    pub fn due(&mut self, now: Instant) -> Vec<(PathBuf, Vec<String>)> {
        let mut due = Vec::new();
        self.told.retain(|folder, told| {
            if now < told.at + CHANGE_INTERVAL {
                return true;
            }
            let Some(changed) = told.waiting.take() else { return false };
            due.push((folder.clone(), changed.into_names()));
            told.at = now;
            true
        });
        due
    }

    /// When the next waiting change is due.
    pub fn next_due(&self) -> Option<Instant> {
        self.told.values().filter(|t| t.waiting.is_some()).map(|t| t.at + CHANGE_INTERVAL).min()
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

/// A list showing `folder` (a real folder) had an event (`changed`: what changed, for `FOLDER_CHANGED`, asked only
/// when a plugin listens); the plugins that subscribed to folder events hear it.
pub fn event(folder: &Path, reason: u32, changed: impl FnOnce() -> Changed, cx: &mut App) {
    if Shared::get(cx).plugins.view.subscribers(EVENT_FOLDER).next().is_none() {
        return;
    }
    let now = Instant::now();
    let decision = cx.default_global::<FolderEvents>().collector.event(folder, reason, changed(), now);
    match decision {
        Decision::Now(names) => Shared::get(cx).plugins.folder_event(folder, reason, names),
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
                for (folder, names) in due {
                    plugins.folder_event(&folder, FOLDER_CHANGED, names);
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

    fn names(list: &[&str]) -> Changed {
        Changed::Names(list.iter().map(|n| (*n).to_owned()).collect())
    }

    #[test]
    fn a_folder_that_keeps_changing_is_told_once_per_interval() {
        let (mut c, t0, a) = (Collector::default(), Instant::now(), Path::new("/a"));
        assert_eq!(c.event(a, FOLDER_SHOWN, Changed::Any, t0), Decision::Now(Vec::new()));
        // Two lists show the folder; the watcher reports it every half second.
        for i in 0..8 {
            let t = t0 + Duration::from_millis(250 * i);
            let name = format!("f{}", i % 3);
            assert_eq!(c.event(a, FOLDER_CHANGED, names(&[&name]), t), Decision::Waits);
            assert_eq!(c.event(a, FOLDER_CHANGED, names(&[&name]), t), Decision::Waits);
        }
        assert_eq!(c.next_due(), Some(t0 + CHANGE_INTERVAL));
        assert!(c.due(t0 + CHANGE_INTERVAL / 2).is_empty());
        let t1 = t0 + CHANGE_INTERVAL;
        // The names of every change of the interval, each once.
        let told = vec![(PathBuf::from("/a"), vec!["f0".to_owned(), "f1".into(), "f2".into()])];
        assert_eq!(c.due(t1), told);
        assert_eq!(c.next_due(), None);
        // Quiet for an interval: the folder is forgotten, its next change is told at once.
        assert!(c.due(t1 + CHANGE_INTERVAL).is_empty());
        assert!(c.told.is_empty());
        let now = c.event(a, FOLDER_CHANGED, names(&["new"]), t1 + CHANGE_INTERVAL);
        assert_eq!(now, Decision::Now(vec!["new".into()]));
    }

    #[test]
    fn shown_and_refreshed_go_at_once_and_take_a_waiting_change_along() {
        let (mut c, t0) = (Collector::default(), Instant::now());
        let (a, b) = (Path::new("/a"), Path::new("/b"));
        assert_eq!(c.event(a, FOLDER_CHANGED, names(&["x"]), t0), Decision::Now(vec!["x".into()]));
        assert_eq!(c.event(b, FOLDER_CHANGED, names(&["y"]), t0), Decision::Now(vec!["y".into()]));
        let soon = t0 + Duration::from_millis(100);
        assert_eq!(c.event(a, FOLDER_CHANGED, names(&["x"]), soon), Decision::Waits);
        assert_eq!(c.event(b, FOLDER_CHANGED, Changed::Any, soon), Decision::Waits);
        let t1 = t0 + Duration::from_millis(500);
        // Shown or refreshed: no names, the plugins read the whole folder.
        assert_eq!(c.event(a, FOLDER_REFRESHED, Changed::Any, t1), Decision::Now(Vec::new()));
        assert_eq!(c.event(a, FOLDER_SHOWN, names(&["z"]), t1), Decision::Now(Vec::new()));
        // A change whose names are not known makes the waiting change one of the whole folder.
        assert_eq!(c.due(t0 + CHANGE_INTERVAL), vec![(PathBuf::from("/b"), Vec::new())]);
        assert_eq!(c.next_due(), None);
    }

    #[test]
    fn too_many_or_unreadable_names_mean_the_whole_folder() {
        let many: Vec<String> = (0..=EVENT_PATHS_MAX).map(|i| format!("f{i}")).collect();
        assert_eq!(Changed::of(many.iter().map(std::ffi::OsStr::new)), Changed::Any);
        assert_eq!(Changed::of(many[1..].iter().map(std::ffi::OsStr::new)).into_names().len(), EVENT_PATHS_MAX);
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            assert_eq!(Changed::of([std::ffi::OsStr::from_bytes(b"\xff")]), Changed::Any);
        }
    }

    #[test]
    fn folders_told_long_ago_are_forgotten_without_a_timer() {
        let (mut c, t0) = (Collector::default(), Instant::now());
        for i in 0..100 {
            c.event(Path::new(&format!("/f{i}")), FOLDER_SHOWN, Changed::Any, t0);
        }
        c.event(Path::new("/new"), FOLDER_SHOWN, Changed::Any, t0 + CHANGE_INTERVAL);
        assert_eq!(c.told.len(), 1);
    }
}
