//! One operation as the UI sees it: its texts and drives, the job once it runs (until then it waits in the queue),
//! its progress ([`TaskProgress`]), the conflicts the user decides ([`TaskConflicts`]), how it ended,
//! and where its card is ([`TaskCard`]).

use super::queue::{SHOW_WAITING_AFTER, Waiting};
use super::spec::TaskText;
use super::task_card::TaskCard;
use super::task_conflicts::TaskConflicts;
use super::task_progress::TaskProgress;
use filemar_core::job::Job;
use filemar_core::session::WindowId;
use filemar_core::undo::UndoEntry;
use filemar_fs::control::Control;
use filemar_fs::transfer::DriveKey;
use filemar_fs::transfer::JobId;
use filemar_fs::transfer::{ConflictRequest, JobKind, OpOutcome, QueueState, Resolution};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

/// A running operation shows its card in its window after this long.
const AUTO_SHOW_AFTER: Duration = Duration::from_millis(1500);

pub(crate) struct Task {
    id: JobId,
    /// Session id of the window that started the operation (its undo stack gets the result; empty once it closed).
    origin: Option<WindowId>,
    text: TaskText,
    /// The drives it uses (`filemar_fs::transfer::drive_key`).
    drives: Vec<DriveKey>,
    /// Not started yet: what starts it, and what it waits for.
    waiting: Option<Waiting>,
    control: Control,
    job: Option<Job>,
    progress: TaskProgress,
    conflicts: TaskConflicts,
    ended: Option<Ended>,
    card: TaskCard,
}

/// How a finished operation ended.
pub(crate) struct Ended {
    pub(crate) outcome: OpOutcome,
    /// Errors as "path: message" lines (copied).
    pub(crate) errors_text: String,
    /// Errors as "name · message" lines (the list in the card, selectable).
    pub(crate) errors_shown: String,
}

impl Task {
    /// A task without its job yet: [`Task::launch`] gives it one, or it waits in the queue first.
    pub(super) fn new(
        id: JobId,
        origin: WindowId,
        text: TaskText,
        drives: Vec<DriveKey>,
        conflicts: Option<Receiver<ConflictRequest>>,
    ) -> Self {
        if let Some(result) = &text.compare {
            crate::compared::register(id, result);
        }
        Self {
            id,
            origin: Some(origin),
            text,
            drives,
            waiting: None,
            control: Control::new(),
            job: None,
            progress: TaskProgress::new(),
            conflicts: TaskConflicts::new(conflicts),
            ended: None,
            card: TaskCard::default(),
        }
    }

    pub(crate) fn id(&self) -> JobId {
        self.id
    }

    /// The window that started it (`None`: that window closed).
    pub(crate) fn origin(&self) -> Option<&WindowId> {
        self.origin.as_ref()
    }

    /// Its window closed: no window takes its undo entry.
    pub(super) fn clear_origin(&mut self) {
        self.origin = None;
    }

    pub(crate) fn text(&self) -> &TaskText {
        &self.text
    }

    pub(crate) fn drives(&self) -> &[DriveKey] {
        &self.drives
    }

    pub(crate) fn progress(&self) -> &TaskProgress {
        &self.progress
    }

    pub(crate) fn conflicts(&self) -> &TaskConflicts {
        &self.conflicts
    }

    pub(super) fn conflicts_mut(&mut self) -> &mut TaskConflicts {
        &mut self.conflicts
    }

    pub(crate) fn card(&self) -> &TaskCard {
        &self.card
    }

    pub(super) fn card_mut(&mut self) -> &mut TaskCard {
        &mut self.card
    }

    /// How it ended (`None` while it runs or waits).
    pub(crate) fn ended(&self) -> Option<&Ended> {
        self.ended.as_ref()
    }

    /// The job runs from now on (it was just created, or its turn in the queue came); a job that could not start ends
    /// the task with the reason as its one error.
    pub(super) fn launch(&mut self, job: std::io::Result<Job>) {
        self.waiting = None;
        match job {
            Ok(job) => {
                self.control = job.control().clone();
                self.progress.restart(job.progress());
                self.job = Some(job);
            }
            Err(e) => {
                let message = filemar_i18n::tf!("ops.cannot_start_operation", e);
                let error = filemar_fs::transfer::OpError { path: PathBuf::new(), message };
                self.end(OpOutcome { errors: vec![error], ..OpOutcome::default() }, Instant::now());
            }
        }
    }

    /// Still in the queue: no worker yet.
    pub(crate) fn is_waiting(&self) -> bool {
        self.waiting.is_some()
    }

    /// What it waits for in the queue.
    pub(crate) fn waiting(&self) -> Option<&Waiting> {
        self.waiting.as_ref()
    }

    pub(super) fn waiting_mut(&mut self) -> &mut Option<Waiting> {
        &mut self.waiting
    }

    /// The task as the queue sees it.
    pub(crate) fn queue_state(&self) -> QueueState {
        match &self.waiting {
            _ if self.is_finished() => QueueState::Finished,
            Some(w) if w.held() => QueueState::Held,
            Some(_) => QueueState::Waiting,
            None if self.control.is_paused() => QueueState::Paused,
            None => QueueState::Running,
        }
    }

    /// "Copying 3 items to “Documents”" while running, "Copied …" afterwards.
    pub(crate) fn title(&self) -> &str {
        if self.is_finished() { &self.text.done } else { &self.text.running }
    }

    pub(crate) fn is_finished(&self) -> bool {
        self.ended.is_some()
    }

    /// The result of a finished comparison.
    pub(crate) fn compare_result(&self) -> Option<&filemar_fs::compare::CompareResult> {
        self.text.compare.as_ref().and_then(|r| r.get()).filter(|_| !self.is_cancelled())
    }

    /// Ended by Cancel.
    pub(crate) fn is_cancelled(&self) -> bool {
        self.ended.as_ref().is_some_and(|e| e.outcome.cancelled)
    }

    /// Paused by the user; a waiting task is held (it neither starts nor blocks others).
    pub(crate) fn is_paused(&self) -> bool {
        match &self.waiting {
            Some(w) => w.held(),
            None => self.control.is_paused(),
        }
    }

    pub(crate) fn error_count(&self) -> usize {
        self.ended.as_ref().map_or(0, |e| e.outcome.errors.len())
    }

    /// Something for the poll task: it runs, it waits and was cancelled, counts or has its card still to come, or a
    /// content comparison is pending.
    pub(super) fn needs_poll(&self) -> bool {
        let running = !self.is_finished() && !self.is_waiting();
        let waiting = self
            .waiting
            .as_ref()
            .is_some_and(|w| self.control.is_cancelled() || w.is_counting() || !self.card.auto_shown());
        running || waiting || self.conflicts.is_comparing()
    }

    /// A task running or waiting this long wants its card once (the user sees that it takes long or waits).
    pub(super) fn show_card_if_long(&mut self, now: Instant) {
        if self.card.auto_shown() {
            return;
        }
        let long = match &self.waiting {
            Some(w) => now.duration_since(w.since()) >= SHOW_WAITING_AFTER,
            None => !self.is_finished() && now.duration_since(self.progress.started()) >= AUTO_SHOW_AFTER,
        };
        if long {
            self.card.show_once(now);
        }
    }

    /// Takes the progress, a new conflict and the outcome. `Some` when the task has just finished, with its undo step
    /// for the window that started it.
    pub(super) fn poll(&mut self, now: Instant) -> Option<Option<UndoEntry>> {
        if self.is_finished() {
            return None;
        }
        if let Some(waiting) = &mut self.waiting {
            if !self.control.is_cancelled() {
                waiting.poll_count();
                return None;
            }
            // Cancelled before it started: it ends without having done anything.
            waiting.stop_count();
            self.waiting = None;
            self.end(OpOutcome { cancelled: true, ..OpOutcome::default() }, now);
            return Some(None);
        }
        self.progress.poll(now);
        if self.conflicts.poll() {
            self.card.want(Some(now));
        }
        if !self.job.as_ref().is_some_and(Job::is_finished) {
            return None;
        }
        let result = self.job.take().map(Job::wait).unwrap_or_default();
        self.progress.refresh();
        self.end(result.outcome, now);
        Some(result.undo)
    }

    /// Takes `outcome` as the end of the task.
    fn end(&mut self, outcome: OpOutcome, now: Instant) {
        let (errors_text, errors_shown) = (outcome.errors_text(), shown_errors(&outcome));
        self.conflicts.clear();
        self.progress.finish(now);
        // Failed items are shown even when the operation was quick or its card was hidden, and so is the answer of
        // a comparison.
        let show = !outcome.errors.is_empty() || self.text.kind == JobKind::Compare;
        self.card.want((!outcome.cancelled && show).then_some(now));
        self.ended = Some(Ended { outcome, errors_text, errors_shown });
    }

    /// Pauses or resumes it; a waiting task is held or let go (the queue decides again, `Operations::toggle_pause`).
    pub(super) fn toggle_pause(&mut self) {
        if let Some(w) = &mut self.waiting {
            w.toggle_held();
            return;
        }
        if self.is_paused() {
            self.control.resume();
        } else {
            self.control.pause();
        }
        self.progress.restart_rate();
    }

    /// Cancels it; a waiting task ends with the next poll.
    pub(super) fn cancel(&mut self) {
        // Cancelling while a conflict waits: the dropped reply channel cancels the operation.
        self.conflicts.drop_pending();
        self.control.cancel();
    }

    /// Answers the pending conflict.
    pub(super) fn decide(&mut self, resolution: Resolution) {
        self.conflicts.decide(resolution);
    }
}

/// Error lines shown in a card (Copy takes all of them).
pub(super) const MAX_ERROR_LINES: usize = 200;

/// The first [`MAX_ERROR_LINES`] errors as "name · message" lines.
fn shown_errors(outcome: &OpOutcome) -> String {
    let mut out = String::new();
    for e in outcome.errors.iter().take(MAX_ERROR_LINES) {
        if !out.is_empty() {
            out.push('\n');
        }
        match e.path.file_name() {
            Some(name) => out.push_str(&name.to_string_lossy()),
            None => out.push_str(&e.path.to_string_lossy()),
        }
        out.push_str(" · ");
        out.push_str(&e.message);
    }
    out
}
