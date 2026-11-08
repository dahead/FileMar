//! Notifications and progress cards of the plugins (API 0.3), shown in the window the user works in: notifications
//! stay a few seconds, progress cards until the plugin ends them (with Cancel when the plugin allows it).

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
}

#[derive(Default)]
pub struct Notes {
    pub notes: Vec<Note>,
    pub progress: Vec<ProgressCard>,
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

    pub fn start(&mut self, plugin: &str, id: u64, title: String, cancellable: bool) {
        self.progress.retain(|p| !(p.plugin == plugin && p.id == id));
        let card = ProgressCard {
            plugin: plugin.to_owned(),
            id,
            title,
            text: String::new(),
            fraction: None,
            cancellable,
            cancelled: false,
            glide: Glide::default(),
        };
        self.progress.push(card);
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
        notes.start("p", 1, "Work".into(), true);
        notes.update("p", 1, 0.6, "a".into());
        notes.update("p", 1, 0.4, String::new());
        assert_eq!((notes.progress[0].fraction, notes.progress[0].text.as_str()), (Some(0.6), "a"));
        assert!(notes.cancel("p", 1) && !notes.cancel("p", 1));
        notes.remove_plugin("p");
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
