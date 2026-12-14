//! The operations of the process in the order they were started, with what is asked of all of them: counts, the
//! overall progress and its bar, the status bar's line, and which window shows which card. Cards are claimed by the
//! window that started the operation (or by any window after a short grace, when that one was closed), hidden with ✕
//! (the jobs tab still lists the operations), and finished ones without errors expire after
//! `metrics::OPS_DONE_SHOWN` unless the pointer is on them.

use super::Task;
use super::handover::Handover;
use super::history::{JobRecord, OpHistory};
use super::progress::Glide;
use super::task::Polled;
use filemar_core::session::WindowId;
use filemar_core::step::Step;
use filemar_fs::transfer;
use filemar_fs::transfer::JobId;
use filemar_i18n::{t, tf, tn};
use std::time::{Duration, Instant};

/// A finished card without errors goes away after this long.
pub(super) const DONE_SHOWN: Duration = filemar_ui_base::theme::metrics::OPS_DONE_SHOWN;

/// A task that wants its card shown and whose window does not take it within this time goes to any window
/// (its window was closed).
const CLAIM_GRACE: Duration = Duration::from_millis(500);

#[derive(Default)]
pub(crate) struct TaskList {
    tasks: Vec<Task>,
    /// The overall progress bar's shown value.
    total: Glide,
}

/// Operations that Pause all acts on: running and not waiting for a decision.
fn pausable(t: &Task) -> bool {
    !t.is_finished() && t.conflicts().pending().is_none()
}

impl TaskList {
    pub(crate) fn iter(&self) -> std::slice::Iter<'_, Task> {
        self.tasks.iter()
    }

    pub(super) fn iter_mut(&mut self) -> std::slice::IterMut<'_, Task> {
        self.tasks.iter_mut()
    }

    /// Task `id`.
    pub(crate) fn find(&self, id: JobId) -> Option<&Task> {
        self.tasks.iter().find(|t| t.id() == id)
    }

    /// Adds a started task; the overall bar starts again at zero when nothing else is active.
    pub(super) fn push(&mut self, task: Task) {
        if self.active_count() == 0 {
            self.total.reset();
        }
        self.tasks.push(task);
    }

    /// Removes the tasks `gone` picks; finished ones are kept in `history` as records for the jobs view.
    pub(super) fn retire(&mut self, mut gone: impl FnMut(&Task) -> bool, history: &mut OpHistory) {
        let now = Instant::now();
        self.tasks.retain(|task| {
            if !gone(task) {
                return true;
            }
            if task.is_finished() {
                history.push(JobRecord::of(task, now));
            }
            false
        });
    }

    /// Operations not finished yet: running, paused or waiting in the queue.
    pub(crate) fn active(&self) -> impl Iterator<Item = &Task> {
        self.tasks.iter().filter(|t| !t.is_finished())
    }

    /// Operations whose worker runs (also paused ones), not the waiting ones.
    pub(crate) fn running(&self) -> impl Iterator<Item = &Task> {
        self.active().filter(|t| !t.is_waiting())
    }

    pub(crate) fn active_count(&self) -> usize {
        self.active().count()
    }

    pub(crate) fn any_conflict(&self) -> bool {
        self.tasks.iter().any(|t| t.conflicts().pending().is_some())
    }

    pub(crate) fn error_count(&self) -> usize {
        self.tasks.iter().map(Task::error_count).sum()
    }

    /// Something to poll: an operation runs, a content comparison is pending, or a waiting one needs it.
    pub(super) fn busy(&self) -> bool {
        self.tasks.iter().any(Task::needs_poll)
    }

    /// Takes progress, conflicts and outcomes of every operation, handing what finished ones leave to `handover`;
    /// true when one has just ended.
    pub(super) fn poll(&mut self, now: Instant, handover: &mut Handover) -> bool {
        let mut ended = false;
        for task in &mut self.tasks {
            task.show_card_if_long(now);
            if let Polled::Ended { undo } = task.poll(now) {
                ended = true;
                handover.record(task, undo);
            }
        }
        // A search leaves neither a finished card nor a record: the list that started it shows the result.
        self.tasks.retain(|t| !t.is_finished() || t.text().kind.leaves_record());
        ended
    }

    /// Moves the overall bar to the current progress.
    pub(super) fn update_total(&mut self, now: Instant) {
        let fraction = self.fraction();
        self.total.set(fraction, now);
    }

    /// The overall progress bar's shown value.
    pub(crate) fn total_glide(&self) -> &Glide {
        &self.total
    }

    /// Overall progress of the running operations (0..=1), by bytes where known; a search has no total and counts
    /// for nothing.
    pub(crate) fn fraction(&self) -> f32 {
        let (mut done, mut total, mut items_done, mut items_total) = (0u64, 0u64, 0u64, 0u64);
        for t in self.running().filter(|t| !t.text().kind.finds()) {
            let s = t.progress().snapshot();
            done += s.done_bytes;
            total += s.total_bytes;
            items_done += s.done_items;
            items_total += s.total_items;
        }
        let (d, t) = if total > 0 { (done, total) } else { (items_done, items_total) };
        if t == 0 { 0.0 } else { (d as f64 / t as f64).min(1.0) as f32 }
    }

    /// Still counting what to do (no totals yet), or only searches run (they have none).
    pub(crate) fn is_indeterminate(&self) -> bool {
        self.running().all(|t| t.text().kind.finds() || t.progress().snapshot().phase == transfer::Phase::Scanning)
    }

    /// One line for the status bar.
    pub(crate) fn summary(&self) -> String {
        let running = self.running().count();
        let waiting = self.tasks.iter().filter(|t| t.is_waiting() && !t.is_finished()).count();
        if self.any_conflict() {
            return t("ops.waiting_decision").to_owned();
        }
        let line = match running {
            0 if waiting > 0 => return tn!("ops.jobs_waiting", waiting),
            0 => match self.error_count() {
                0 if self.tasks.is_empty() => t("ops.no_file_operations").to_owned(),
                0 => t("ops.all_file_operations_done").to_owned(),
                n => tn!("ops.file_operations_finished_errors", n),
            },
            1 => match self.running().next() {
                // A search says what it found, it has no percentage.
                Some(task) if task.text().kind.finds() => {
                    format!("{} · {}", task.title(), super::card::found(task.progress().snapshot()))
                }
                task => {
                    let title = task.map_or("", Task::title);
                    format!("{title} · {}", filemar_ui_base::format::percent_text(self.fraction()))
                }
            },
            n => tf!("ops.operations_percent", n, (self.fraction() * 100.0).floor() as u32),
        };
        match waiting {
            0 => line,
            n => format!("{line} · {}", tn!("ops.n_waiting", n)),
        }
    }

    /// Every error of every operation, grouped by operation.
    pub(crate) fn all_errors_text(&self) -> String {
        let mut text = String::new();
        for t in self.tasks.iter() {
            let Some(ended) = t.ended().filter(|e| !e.outcome.errors.is_empty()) else { continue };
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&super::error_lines::copied(t.title(), &ended.outcome.errors));
            text.push('\n');
        }
        text
    }

    /// Whether Pause all has anything to act on.
    pub(crate) fn any_pausable(&self) -> bool {
        self.tasks.iter().any(pausable)
    }

    pub(crate) fn all_paused(&self) -> bool {
        self.tasks.iter().filter(|t| pausable(t)).all(Task::is_paused)
    }

    /// Whether the waiting task `id` can move up (previous) or down (next).
    pub(crate) fn can_move_waiting(&self, id: JobId, step: Step) -> bool {
        let Some(at) = self.tasks.iter().position(|t| t.id() == id && t.is_waiting()) else { return false };
        match step {
            Step::Previous => self.tasks[..at].iter().any(Task::is_waiting),
            Step::Next => self.tasks[at + 1..].iter().any(Task::is_waiting),
        }
    }

    /// Moves the waiting task `id` before the waiting task in front of it (previous) or after the one behind it
    /// (next); true when it moved.
    pub(super) fn move_waiting(&mut self, id: JobId, step: Step) -> bool {
        let Some(at) = self.tasks.iter().position(|t| t.id() == id && t.is_waiting()) else { return false };
        let other = match step {
            Step::Previous => self.tasks[..at].iter().rposition(Task::is_waiting),
            Step::Next => self.tasks[at + 1..].iter().position(Task::is_waiting).map(|i| at + 1 + i),
        };
        let Some(other) = other else { return false };
        self.tasks.swap(at, other);
        true
    }

    /// The operations whose cards `window` shows, oldest first.
    pub(crate) fn cards<'a>(&'a self, window: &'a WindowId) -> impl Iterator<Item = &'a Task> {
        self.tasks.iter().filter(move |t| t.card().is_in(window))
    }

    /// Whether `window` would get cards from `Operations::claim_cards` (read-only check first, so observers only
    /// change the global when there is something to claim).
    pub(crate) fn wants_cards(&self, window: &WindowId) -> bool {
        let now = Instant::now();
        self.tasks.iter().any(|t| {
            t.card()
                .wanted()
                .is_some_and(|since| t.origin() == Some(window) || now.duration_since(since) >= CLAIM_GRACE)
        })
    }

    /// `window` shows the cards of its operations that take long, wait for a decision or failed (and of other
    /// windows' operations nobody took). True when one of them waits for a decision.
    pub(super) fn claim_cards(&mut self, window: &WindowId) -> bool {
        let now = Instant::now();
        let mut decision = false;
        for task in &mut self.tasks {
            if let Some(since) = task.card().wanted()
                && (task.origin() == Some(window) || now.duration_since(since) >= CLAIM_GRACE)
            {
                task.card_mut().show_in(window);
                decision |= task.conflicts().pending().is_some();
            }
        }
        decision
    }

    /// Whether an operation waits for the user (paused, held, a conflict to decide): it never ends on its own.
    pub(crate) fn stalled(&self) -> bool {
        self.tasks.iter().any(|t| !t.is_finished() && (t.is_paused() || t.conflicts().pending().is_some()))
    }

    /// Every operation that waits for the user shows its card in the next window that looks (its own may be gone).
    pub(super) fn want_stalled_cards(&mut self) {
        let now = Instant::now();
        let at_once = now.checked_sub(CLAIM_GRACE).unwrap_or(now);
        for task in &mut self.tasks {
            let stalled = task.is_paused() || task.conflicts().pending().is_some();
            if !task.is_finished() && stalled && task.card().window().is_none() {
                task.card_mut().want(Some(at_once));
            }
        }
    }

    /// The finished operations without errors that ended [`DONE_SHOWN`] ago and whose card may go: always when no
    /// window shows it, else only with `auto_hide` (the setting) and not while the pointer is on that window's cards
    /// (`hover`). A comparison's card stays until it is closed: it holds the answer.
    pub(super) fn expired(&self, auto_hide: bool, now: Instant, hover: Option<&WindowId>) -> Vec<JobId> {
        let expired = |t: &Task| {
            let done = t.progress().finished_at().is_some_and(|at| now.saturating_duration_since(at) >= DONE_SHOWN);
            let kept = t.text().kind.keeps_card() && !t.is_cancelled();
            let shown = t.card().window().is_some() && (!auto_hide || kept || t.card().window() == hover);
            done && t.error_count() == 0 && !shown
        };
        self.tasks.iter().filter(|t| expired(t)).map(Task::id).collect()
    }

    /// Every card of `window` goes, the operations go on. Returns how many of them still run.
    pub(super) fn hide_cards_of(&mut self, window: &WindowId) -> usize {
        let mut running = 0;
        for task in &mut self.tasks {
            if task.card().is_in(window) {
                task.card_mut().hide();
                running += usize::from(!task.is_finished());
            }
        }
        running
    }

    /// `window` closed: its cards go, and the operations it started belong to no window.
    pub(super) fn window_closed(&mut self, window: &WindowId) {
        for task in &mut self.tasks {
            if task.card().is_in(window) {
                task.card_mut().hide();
            }
            if task.origin() == Some(window) {
                task.clear_origin();
            }
        }
    }
}
