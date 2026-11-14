//! Notifications and progress cards of the plugins (API 0.3), shown in the window the user works in: notifications
//! stay a few seconds, progress cards until the plugin ends them (with Cancel when the plugin allows it). A progress
//! started with `PROGRESS_STATUS_BAR` (API 0.5) shows in the status bar of every window instead of as a card.

use crate::ops::progress::Glide;
use std::time::{Duration, Instant};

/// How long a notification stays.
pub const NOTE_LIFETIME: Duration = Duration::from_secs(6);
/// Notifications shown at most; older ones go first.
const MAX_NOTES: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteLevel {
    Info,
    Warning,
    Error,
}

pub struct Note {
    pub id: u64,
    /// The plugin's name.
    pub source: String,
    pub level: NoteLevel,
    pub title: String,
    pub text: String,
    pub shown: Instant,
}

pub struct ProgressCard {
    pub plugin: String,
    /// The plugin's id of the card.
    pub id: u64,
    pub title: String,
    pub text: String,
    /// `None`: unknown how far.
    pub fraction: Option<f32>,
    pub cancellable: bool,
    /// The user pressed Cancel (the button is gone, the plugin decides when the card ends).
    pub cancelled: bool,
    pub glide: Glide,
    /// Shown in the status bar instead of as a card.
    pub status_bar: bool,
    /// An operation on a plugin's nodes that the user started: its card stands among the file operations and
    /// offers Pause.
    pub operation: bool,
    /// The user paused the operation.
    pub paused: bool,
}

#[derive(Default)]
pub struct Notes {
    pub notes: Vec<Note>,
    pub progress: Vec<ProgressCard>,
    /// The status bar's bar over every status bar progress (the mean of the known fractions).
    pub status_glide: Glide,
    next: u64,
}

impl Notes {
    pub fn notify(&mut self, source: String, level: NoteLevel, title: String, text: String) {
        self.next += 1;
        if self.notes.len() == MAX_NOTES {
            self.notes.remove(0);
        }
        self.notes.push(Note { id: self.next, source, level, title, text, shown: Instant::now() });
    }

    pub fn dismiss(&mut self, id: u64) {
        self.notes.retain(|n| n.id != id);
    }

    /// Drops expired notifications; returns how long until the next one expires.
    pub fn expire(&mut self, now: Instant) -> Option<Duration> {
        self.notes.retain(|n| now.duration_since(n.shown) < NOTE_LIFETIME);
        self.notes.iter().map(|n| NOTE_LIFETIME.saturating_sub(now.duration_since(n.shown))).min()
    }

    pub fn start(&mut self, plugin: &str, id: u64, title: String, cancellable: bool, status_bar: bool) {
        self.progress.retain(|p| !(p.plugin == plugin && p.id == id));
        if status_bar && !self.in_status_bar().any(|_| true) {
            self.status_glide.reset();
        }
        let card = ProgressCard {
            plugin: plugin.to_owned(),
            id,
            title,
            text: String::new(),
            fraction: None,
            cancellable,
            cancelled: false,
            glide: Glide::default(),
            status_bar,
            operation: false,
            paused: false,
        };
        self.progress.push(card);
        self.update_status_glide();
    }

    /// The progress `id` of `plugin` is an operation the user started: a card titled `title` among the file
    /// operations, whatever it showed as before.
    pub fn start_operation(&mut self, plugin: &str, id: u64, title: String) {
        self.start(plugin, id, title, true, false);
        if let Some(card) = self.progress.last_mut() {
            card.operation = true;
        }
    }

    /// The user paused or resumed the operation `id` of `plugin`; false when there is no such card.
    pub fn pause(&mut self, plugin: &str, id: u64, paused: bool) -> bool {
        let card = self.progress.iter_mut().find(|p| p.plugin == plugin && p.id == id && p.operation);
        card.map(|card| card.paused = paused).is_some()
    }

    /// The progresses shown as cards at the lower right.
    pub fn cards(&self) -> impl Iterator<Item = &ProgressCard> {
        self.progress.iter().filter(|p| !p.status_bar && !p.operation)
    }

    /// The operations on plugins' nodes, shown as cards among the file operations.
    pub fn operations(&self) -> impl Iterator<Item = &ProgressCard> {
        self.progress.iter().filter(|p| p.operation)
    }

    /// The progresses shown in the status bar.
    pub fn in_status_bar(&self) -> impl Iterator<Item = &ProgressCard> {
        self.progress.iter().filter(|p| p.status_bar)
    }

    /// Whether the status bar's bar has no known value: some progress there does not know how far it is.
    pub fn status_indeterminate(&self) -> bool {
        self.in_status_bar().any(|p| p.fraction.is_none())
    }

    fn update_status_glide(&mut self) {
        let (mut sum, mut n) = (0.0, 0);
        for p in self.in_status_bar() {
            sum += p.fraction.unwrap_or(0.0);
            n += 1;
        }
        if n > 0 {
            self.status_glide.set(sum / n as f32, Instant::now());
        }
    }

    pub fn update(&mut self, plugin: &str, id: u64, fraction: f32, text: String) {
        let Some(card) = self.progress.iter_mut().find(|p| p.plugin == plugin && p.id == id) else { return };
        if fraction >= 0.0 {
            // A bar never moves back.
            let fraction = fraction.max(card.fraction.unwrap_or(0.0));
            card.fraction = Some(fraction);
            card.glide.set(fraction, Instant::now());
        }
        if !text.is_empty() {
            card.text = text;
        }
        if card.status_bar {
            self.update_status_glide();
        }
    }

    pub fn end(&mut self, plugin: &str, id: u64) {
        self.progress.retain(|p| !(p.plugin == plugin && p.id == id));
    }

    /// The user pressed Cancel on card `id` of `plugin`; true if it was not cancelled yet.
    pub fn cancel(&mut self, plugin: &str, id: u64) -> bool {
        let Some(card) = self.progress.iter_mut().find(|p| p.plugin == plugin && p.id == id) else { return false };
        !std::mem::replace(&mut card.cancelled, true)
    }

    /// Everything of `plugin` goes (it was turned off or unloaded).
    pub fn remove_plugin(&mut self, plugin: &str) {
        self.progress.retain(|p| p.plugin != plugin);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_never_moves_back_and_cancels_once() {
        let mut notes = Notes::default();
        notes.start("p", 1, "Work".into(), true, false);
        notes.update("p", 1, 0.6, "a".into());
        notes.update("p", 1, 0.4, String::new());
        assert_eq!((notes.progress[0].fraction, notes.progress[0].text.as_str()), (Some(0.6), "a"));
        assert!(notes.cancel("p", 1) && !notes.cancel("p", 1));
        notes.remove_plugin("p");
        assert!(notes.progress.is_empty());
    }

    #[test]
    fn status_bar_progress_is_kept_apart_from_the_cards() {
        let mut notes = Notes::default();
        notes.start("p", 1, "Card".into(), false, false);
        notes.start("p", 2, "Bar".into(), true, true);
        notes.start("q", 3, "Bar too".into(), false, true);
        assert_eq!(notes.cards().map(|c| c.id).collect::<Vec<_>>(), [1]);
        assert_eq!(notes.in_status_bar().map(|c| c.id).collect::<Vec<_>>(), [2, 3]);
        assert!(notes.status_indeterminate());
        notes.update("p", 2, 0.5, String::new());
        notes.update("q", 3, 1.0, String::new());
        assert!(!notes.status_indeterminate());
        let later = Instant::now() + Duration::from_secs(5);
        assert!((notes.status_glide.shown(later, false) - 0.75).abs() < 1e-4, "the mean of the known values");
    }

    #[test]
    fn an_operation_has_a_card_of_its_own_kind_that_can_be_paused() {
        let mut notes = Notes::default();
        notes.start(":wait", 1, "Waiting".into(), true, true);
        notes.start_operation(":wait", 1, "Deleting 3 items".into());
        assert_eq!((notes.cards().count(), notes.in_status_bar().count(), notes.operations().count()), (0, 0, 1));
        assert!(notes.pause(":wait", 1, true) && notes.progress[0].paused && !notes.pause(":wait", 2, true));
        notes.end(":wait", 1);
        assert!(notes.progress.is_empty());
    }

    #[test]
    fn notifications_expire() {
        let mut notes = Notes::default();
        notes.notify("p".into(), NoteLevel::Info, "T".into(), String::new());
        assert!(notes.expire(Instant::now()).is_some());
        assert!(notes.expire(Instant::now() + NOTE_LIFETIME).is_none() && notes.notes.is_empty());
    }
}
