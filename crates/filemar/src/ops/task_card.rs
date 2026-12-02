//! Where an operation's card is: the window showing it, since when the operation wants it shown (long-running, a new
//! conflict, failed items) until a window takes it, whether it was shown once for taking long, and whether its error
//! list is open.

use filemar_core::session::WindowId;
use std::time::Instant;

#[derive(Default)]
pub(crate) struct TaskCard {
    /// Session id of the window that shows the card (`None`: hidden, the status bar still counts the task).
    window: Option<WindowId>,
    /// Since when the task wants its card to be shown, until a window shows it.
    wanted: Option<Instant>,
    /// The card was shown because the task took long (once per task).
    auto_shown: bool,
    errors_open: bool,
}

impl TaskCard {
    /// The window showing the card.
    pub(crate) fn window(&self) -> Option<&WindowId> {
        self.window.as_ref()
    }

    pub(crate) fn is_in(&self, window: &WindowId) -> bool {
        self.window.as_ref() == Some(window)
    }

    /// Since when the task wants its card shown.
    pub(crate) fn wanted(&self) -> Option<Instant> {
        self.wanted
    }

    pub(super) fn want(&mut self, since: Option<Instant>) {
        self.wanted = since;
    }

    pub(crate) fn auto_shown(&self) -> bool {
        self.auto_shown
    }

    /// The task took long: it wants its card once, unless a window shows it already.
    pub(super) fn show_once(&mut self, now: Instant) {
        self.auto_shown = true;
        if self.window.is_none() {
            self.wanted.get_or_insert(now);
        }
    }

    /// `window` shows the card from now on.
    pub(super) fn show_in(&mut self, window: &WindowId) {
        self.wanted = None;
        self.window = Some(window.to_owned());
    }

    pub(super) fn hide(&mut self) {
        self.window = None;
    }

    /// The error list is expanded.
    pub(crate) fn errors_open(&self) -> bool {
        self.errors_open
    }

    pub(super) fn toggle_errors(&mut self) {
        self.errors_open = !self.errors_open;
    }
}
