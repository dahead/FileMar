//! Waits for a plugin's answer that take long. No request to a plugin has a time limit: a wait ends with the
//! answer, with its reason (the selection moved on, the tab closed, the folder was left) or with the user's
//! Cancel. A wait longer than [`SHOW_AFTER`] shows in the status bar of every window as "Waiting for <plugin> …"
//! with the job's progress and a ✕ that gives it up ([`super::notes`], a status bar progress of [`KEY`]). A wait
//! for an operation the user started ([`Wait::operation`]) becomes a card among the file operations once its
//! plugin reports progress, with Pause and Cancel.
//!
//! Each plugin also has a limit of open requests about files and nodes ([`Slot`]), so that a silent plugin holds
//! up only requests to itself and never every worker of a pool.

use super::pump::EventSender;
use filemar_plugin_host::client::{HostEvent, JobProgress, WaitState};
use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// A wait shows in the status bar once it is this long (the user should not wonder what filemar is doing).
pub const SHOW_AFTER: Duration = Duration::from_millis(400);
/// The "plugin" of the status bar progress of a wait.
pub const KEY: &str = ":wait";
/// Open requests of one kind (icons, thumbnails, previews, …) to one plugin; fewer than a pool has workers.
const OPEN_MAX: usize = 1;

static NEXT: AtomicU64 = AtomicU64::new(1);
static EVENTS: Mutex<Option<EventSender>> = Mutex::new(None);
/// The shown waits the user gave up.
static CANCELLED: Mutex<Vec<u64>> = Mutex::new(Vec::new());
/// The shown operations the user paused.
static PAUSED: Mutex<Vec<u64>> = Mutex::new(Vec::new());
/// The open requests: (plugin, kind).
static OPEN: Mutex<Vec<(String, u32)>> = Mutex::new(Vec::new());

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Where waits report to (the plugins' event pump).
pub fn set_events(events: Option<EventSender>) {
    *lock(&EVENTS) = events;
}

fn send(id: u64, plugin: &str, state: WaitState) {
    if let Some(events) = &*lock(&EVENTS) {
        events.send(HostEvent::Waiting { id, plugin: plugin.to_owned(), state });
    }
}

/// The user gave up the shown wait `id`.
pub fn cancel(id: u64) {
    lock(&CANCELLED).push(id);
}

/// The user paused or resumed the operation of the shown wait `id`.
pub fn pause(id: u64, paused: bool) {
    let mut list = lock(&PAUSED);
    list.retain(|known| *known != id);
    if paused {
        list.push(id);
    }
}

/// One wait for an answer of `plugin`, from its start to its drop.
pub struct Wait {
    id: u64,
    plugin: String,
    since: Instant,
    shown: Cell<bool>,
    /// An operation: the title of its card, until the card is shown.
    card: std::cell::RefCell<Option<String>>,
}

impl Wait {
    pub fn new(plugin: &str) -> Wait {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let (shown, card) = (Cell::new(false), std::cell::RefCell::new(None));
        Wait { id, plugin: plugin.to_owned(), since: Instant::now(), shown, card }
    }

    /// A wait for an operation the user started (`title`: what it does, "Deleting 3 items"): it shows as a card
    /// with Pause and Cancel from the first progress its plugin reports.
    pub fn operation(plugin: &str, title: String) -> Wait {
        let wait = Wait::new(plugin);
        *wait.card.borrow_mut() = Some(title);
        wait
    }

    /// Whether the user paused the operation (asked while waiting, like [`Self::given_up`]).
    pub fn paused(&self) -> bool {
        self.shown.get() && lock(&PAUSED).contains(&self.id)
    }

    /// Called while waiting, a few times a second: shows the wait once it is long. True: the user gave it up.
    pub fn given_up(&self) -> bool {
        if !self.shown.get() {
            if self.since.elapsed() < SHOW_AFTER {
                return false;
            }
            self.shown.set(true);
            send(self.id, &self.plugin, WaitState::Shown);
        }
        lock(&CANCELLED).contains(&self.id)
    }

    /// The plugin reported how far the job is.
    pub fn progress(&self, progress: &JobProgress) {
        if let Some(title) = self.card.borrow_mut().take() {
            self.shown.set(true);
            send(self.id, &self.plugin, WaitState::Card(title));
        }
        if self.shown.get() {
            send(self.id, &self.plugin, WaitState::Progress(progress.clone()));
        }
    }
}

impl Drop for Wait {
    fn drop(&mut self) {
        if self.shown.get() {
            lock(&CANCELLED).retain(|id| *id != self.id);
            lock(&PAUSED).retain(|id| *id != self.id);
            send(self.id, &self.plugin, WaitState::Over);
        }
    }
}

/// One of a plugin's open requests of a kind; dropping it frees the place.
pub struct Slot(String, u32);

impl Slot {
    /// A place for a request of `kind` to `plugin`; `None` while the plugin has [`OPEN_MAX`] of them open.
    pub fn take(plugin: &str, kind: u32) -> Option<Slot> {
        let mut open = lock(&OPEN);
        if open.iter().filter(|(p, k)| p == plugin && *k == kind).count() >= OPEN_MAX {
            return None;
        }
        open.push((plugin.to_owned(), kind));
        Some(Slot(plugin.to_owned(), kind))
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut open = lock(&OPEN);
        if let Some(at) = open.iter().position(|(p, k)| *p == self.0 && *k == self.1) {
            open.swap_remove(at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plugin_has_one_open_request_of_a_kind_and_others_are_not_held_up() {
        let first = Slot::take("waits-test", 1);
        assert!(first.is_some() && Slot::take("waits-test", 1).is_none());
        assert!(Slot::take("waits-test", 2).is_some() && Slot::take("another-plugin", 1).is_some());
        drop(first);
        assert!(Slot::take("waits-test", 1).is_some());
    }

    #[test]
    fn a_short_wait_is_never_shown_and_a_shown_one_can_be_given_up() {
        let wait = Wait::new("waits-test");
        assert!(!wait.given_up() && !wait.shown.get());
        let mut long = Wait::new("waits-test");
        long.since = Instant::now() - SHOW_AFTER;
        assert!(!long.given_up() && long.shown.get());
        cancel(long.id);
        assert!(long.given_up());
        let id = long.id;
        drop(long);
        assert!(!lock(&CANCELLED).contains(&id));
    }

    #[test]
    fn an_operation_is_shown_from_its_first_progress_and_can_be_paused() {
        let wait = Wait::operation("waits-test", "Deleting".into());
        pause(wait.id, true);
        assert!(!wait.paused(), "nothing is shown yet");
        wait.progress(&JobProgress::default());
        assert!(wait.shown.get() && wait.card.borrow().is_none() && wait.paused());
        pause(wait.id, false);
        assert!(!wait.paused() && !wait.given_up());
        pause(wait.id, true);
        let id = wait.id;
        drop(wait);
        assert!(!lock(&PAUSED).contains(&id));
    }
}
