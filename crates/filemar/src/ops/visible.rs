//! Which window shows which operation's card: cards are claimed by the window that started the operation (or by
//! any window after a short grace, when that one was closed), shown again from the status bar, hidden with ✕, and
//! finished ones without errors expire after `metrics::OPS_DONE_SHOWN` unless the pointer is on them.

use super::{DONE_SHOWN, Operations, Task};
use gpui::{App, BorrowAppContext as _};
use std::time::{Duration, Instant};

/// A task that wants its card shown and whose window does not take it within this time goes to any window
/// (its window was closed).
const CLAIM_GRACE: Duration = Duration::from_millis(500);

/// Removes the finished cards without errors whose time is up (see [`Operations::expire`]).
pub fn expire(cx: &mut App) {
    let auto_hide = crate::shared::Shared::get(cx).settings.ops_panel_auto_close;
    if Operations::get(cx).expiring(auto_hide, Instant::now()) {
        cx.update_global::<Operations, _>(|ops, _| ops.expire(auto_hide, Instant::now()));
    }
}

impl Operations {
    /// Whether `window` would get cards from [`Operations::claim_cards`] (read-only check first, so observers
    /// only change the global when there is something to claim).
    pub fn wants_cards(&self, window: &str) -> bool {
        let now = Instant::now();
        self.tasks
            .iter()
            .any(|t| t.wants_card.is_some_and(|since| t.origin == window || now.duration_since(since) >= CLAIM_GRACE))
    }

    /// `window` shows the cards of its operations that take long, wait for a decision or failed (and of other
    /// windows' operations nobody took). True when one of them waits for a decision.
    pub fn claim_cards(&mut self, window: &str) -> bool {
        let now = Instant::now();
        let mut decision = false;
        for task in &mut self.tasks {
            if let Some(since) = task.wants_card
                && (task.origin == window || now.duration_since(since) >= CLAIM_GRACE)
            {
                task.wants_card = None;
                task.card = Some(window.to_owned());
                decision |= task.conflict.is_some();
            }
        }
        decision
    }

    /// The operations whose cards `window` shows, oldest first.
    pub fn cards<'a>(&'a self, window: &'a str) -> impl Iterator<Item = &'a Task> {
        self.tasks.iter().filter(move |t| t.card.as_deref() == Some(window))
    }

    pub fn has_cards(&self, window: &str) -> bool {
        self.cards(window).next().is_some()
    }

    /// `window` shows the card of every operation (status bar click, Edit → Show file operations).
    pub fn show_all(&mut self, window: &str) {
        for task in &mut self.tasks {
            task.card = Some(window.to_owned());
            task.wants_card = None;
        }
    }

    /// ✕ on a card: a running operation goes on without its card, a finished one is removed.
    pub fn hide(&mut self, id: u64) {
        if let Some(task) = self.task_mut(id) {
            task.card = None;
        }
        self.remove(id);
    }

    /// ✕ on the summary card: every card of `window` goes, the operations go on. Returns how many of them still run.
    pub fn hide_all(&mut self, window: &str) -> usize {
        let shown_here = |t: &Task| t.card.as_deref() == Some(window);
        self.retire(|t| shown_here(t) && t.is_finished() && t.error_count() == 0);
        let mut running = 0;
        for task in &mut self.tasks {
            if task.card.as_deref() == Some(window) {
                task.card = None;
                running += usize::from(!task.is_finished());
            }
        }
        running
    }

    /// Whether an operation waits for the user (paused, held, a conflict to decide): it never ends on its own.
    pub fn stalled(&self) -> bool {
        self.tasks.iter().any(|t| !t.is_finished() && (t.is_paused() || t.conflict.is_some()))
    }

    /// Every operation that waits for the user shows its card in the next window that looks (its own may be gone).
    pub fn want_stalled_cards(&mut self) {
        let now = Instant::now();
        let at_once = now.checked_sub(CLAIM_GRACE).unwrap_or(now);
        for task in &mut self.tasks {
            if !task.is_finished() && (task.is_paused() || task.conflict.is_some()) && task.card.is_none() {
                task.wants_card = Some(at_once);
            }
        }
    }

    /// `window` closed: its cards go (finished operations expire and reach the history, running ones go on without
    /// a card), its undo entries and refused messages go with its undo stack, and the operations it started that still
    /// run belong to no window, so their undo entries are not kept for a window that never takes them.
    pub fn window_closed(&mut self, window: &str) {
        for task in &mut self.tasks {
            if task.card.as_deref() == Some(window) {
                task.card = None;
            }
            if task.origin == window {
                task.origin.clear();
            }
        }
        self.undo.retain(|(origin, ..)| origin != window);
        self.refused.retain(|(origin, _)| origin != window);
        if self.hover.as_deref() == Some(window) {
            self.hover = None;
        }
    }

    /// The pointer entered (`true`) or left the cards of `window`.
    pub fn set_hover(&mut self, window: &str, hovered: bool) {
        if hovered {
            self.hover = Some(window.to_owned());
        } else if self.hover.as_deref() == Some(window) {
            self.hover = None;
        }
    }

    /// Whether [`Operations::expire`] would remove anything.
    pub fn expiring(&self, auto_hide: bool, now: Instant) -> bool {
        self.tasks.iter().any(|t| self.expired(t, auto_hide, now))
    }

    /// Removes the finished operations without errors that ended [`DONE_SHOWN`] ago: always when no window shows
    /// their card, else only with `auto_hide` (the setting) and not while the pointer is on that window's cards.
    pub fn expire(&mut self, auto_hide: bool, now: Instant) {
        let gone: Vec<u64> = self.tasks.iter().filter(|t| self.expired(t, auto_hide, now)).map(|t| t.id).collect();
        self.retire(|t| gone.contains(&t.id));
    }

    /// A comparison's card stays until it is closed: it holds the answer.
    fn expired(&self, t: &Task, auto_hide: bool, now: Instant) -> bool {
        let done = t.finished_at.is_some_and(|at| now.saturating_duration_since(at) >= DONE_SHOWN);
        let kept = t.kind == filemar_core::job_queue::JobKind::Compare && !t.is_cancelled();
        let shown = t.card.is_some() && (!auto_hide || kept || t.card == self.hover);
        done && t.error_count() == 0 && !shown
    }
}
