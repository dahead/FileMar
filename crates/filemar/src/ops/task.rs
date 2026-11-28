//! One operation as the UI sees it: its kind and drives, the job once it runs (until then it waits in the queue,
//! `queue.rs`), its progress snapshot, transfer rate, a pending conflict with the optional content comparison, the
//! outcome and undo step once it has finished, and which window shows its card.

use super::Wake;
use super::look::Icon;
use super::progress::Glide;
use super::queue::Waiting;
use super::spec::TaskText;
use filemar_core::job::Job;
use filemar_core::undo::UndoEntry;
use filemar_fs::control::Control;
use filemar_fs::transfer::{
    Conflict, ConflictRequest, Decision, OpOutcome, Phase, Progress, ProgressSnapshot, Resolution, same_content,
};
use filemar_fs::transfer::{JobKind, QueueState};
use filemar_i18n::t;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

/// The transfer rate is re-measured after this long (longer = calmer numbers).
const RATE_WINDOW: Duration = Duration::from_millis(1000);

pub(crate) struct Task {
    pub(crate) id: u64,
    /// Session id of the window that started the operation (its undo stack gets the result).
    pub(crate) origin: String,
    /// "Copying 3 items to “Documents”" while running, "Copied …" afterwards.
    title_running: String,
    title_done: String,
    /// Where the items come from (and go to): the title's tooltip.
    pub(crate) detail: String,
    /// The line icon of its card.
    pub(crate) icon: Icon,
    pub(crate) kind: JobKind,
    /// The drives it uses (`filemar_fs::transfer::drive_key`).
    pub(crate) drives: Vec<String>,
    /// Not started yet: what starts it, and what it waits for.
    pub(super) waiting: Option<Waiting>,
    pub(crate) control: Control,
    progress: Arc<Progress>,
    job: Option<Job>,
    /// Conflicts the user decides (`None`: the operation's policy answers them).
    conflicts: Option<Receiver<ConflictRequest>>,
    pub(crate) conflict: Option<PendingConflict>,
    pub(crate) outcome: Option<OpOutcome>,
    /// The finished operation's undo step, until the operations hand it to the window.
    pub(super) undo: Option<UndoEntry>,
    /// Errors as "path: message" lines (copied), built once at the end.
    pub(crate) errors_text: String,
    /// Errors as "name · message" lines (the list in the card, selectable), built once at the end.
    pub(crate) errors_shown: String,
    pub(crate) snapshot: ProgressSnapshot,
    pub(crate) started: Instant,
    pub(crate) finished_at: Option<Instant>,
    rate: Rate,
    /// The error list is expanded.
    pub(crate) errors_open: bool,
    /// Folders the operation changes (target and the sources' folders): lists showing them reload when it ends.
    pub(crate) folders: Vec<PathBuf>,
    /// The progress bar's shown value, gliding to the reported one.
    pub(crate) glide: Glide,
    /// The card was shown because the task took long (once per task).
    pub(super) auto_shown: bool,
    /// Since when the task wants its card to be shown (long-running, a new conflict, failed items), until a window
    /// shows it.
    pub(super) wants_card: Option<Instant>,
    /// Session id of the window that shows the card (`None`: hidden, the status bar still counts the task).
    pub(crate) card: Option<String>,
    /// A comparison's result (set when it ends; "Details…" shows it).
    pub(crate) compare: Option<crate::compared::SharedResult>,
}

/// A conflict waiting for the user's decision.
pub(crate) struct PendingConflict {
    pub(crate) conflict: Conflict,
    reply: Sender<Decision>,
    /// "Apply to all remaining conflicts" check box.
    pub(crate) for_all: bool,
    pub(crate) compare: Compare,
}

/// Content comparison of two files with the same size.
pub(crate) enum Compare {
    None,
    Running(Control, Receiver<Result<bool, String>>),
    Done(Result<bool, String>),
}

#[derive(Default)]
struct Rate {
    at: Option<(Instant, u64)>,
    bytes_per_sec: f64,
}

impl Task {
    /// A task without its job yet: [`Task::launch`] gives it one, or it waits in the queue first.
    pub(super) fn new(
        id: u64,
        origin: String,
        text: TaskText,
        drives: Vec<String>,
        conflicts: Option<Receiver<ConflictRequest>>,
    ) -> Self {
        let progress = Arc::new(Progress::default());
        if let Some(result) = &text.compare {
            crate::compared::register(id, result);
        }
        Self {
            id,
            origin,
            title_running: text.running,
            title_done: text.done,
            detail: text.detail,
            icon: text.icon,
            kind: text.kind,
            drives,
            waiting: None,
            control: Control::new(),
            snapshot: progress.snapshot(),
            progress,
            job: None,
            conflicts,
            conflict: None,
            outcome: None,
            undo: None,
            errors_text: String::new(),
            errors_shown: String::new(),
            started: Instant::now(),
            finished_at: None,
            rate: Rate::default(),
            errors_open: false,
            folders: text.folders,
            glide: Glide::default(),
            auto_shown: false,
            wants_card: None,
            card: None,
            compare: text.compare,
        }
    }

    /// The job runs from now on (it was just created, or its turn in the queue came).
    pub(super) fn launch(&mut self, job: Job) {
        self.waiting = None;
        self.control = job.control().clone();
        self.progress = job.progress().clone();
        self.snapshot = job.progress().snapshot();
        self.job = Some(job);
        self.started = Instant::now();
        self.rate = Rate::default();
    }

    /// Its job could not start: it ends with `message` as its one error.
    pub(super) fn fail(&mut self, message: String) {
        self.waiting = None;
        let error = filemar_fs::transfer::OpError { path: PathBuf::new(), message };
        self.end(OpOutcome { errors: vec![error], ..OpOutcome::default() }, Instant::now());
    }

    /// Still in the queue: no worker yet.
    pub(crate) fn is_waiting(&self) -> bool {
        self.waiting.is_some()
    }

    /// The task as the queue sees it.
    pub(crate) fn queue_state(&self) -> QueueState {
        match &self.waiting {
            _ if self.is_finished() => QueueState::Finished,
            Some(w) if w.held => QueueState::Held,
            Some(_) => QueueState::Waiting,
            None if self.control.is_paused() => QueueState::Paused,
            None => QueueState::Running,
        }
    }

    /// The id of the job it waits for (`None`: it does not wait, or it is held).
    pub(crate) fn waits_for(&self) -> Option<u64> {
        self.waiting.as_ref().filter(|w| !w.held).and_then(|w| w.behind)
    }

    pub(crate) fn title(&self) -> &str {
        if self.is_finished() { &self.title_done } else { &self.title_running }
    }

    /// The title while it runs (also for a cancelled one: it did not do what the done title says).
    pub(crate) fn running_title(&self) -> &str {
        &self.title_running
    }

    pub(crate) fn is_finished(&self) -> bool {
        self.outcome.is_some()
    }

    /// The result of a finished comparison.
    pub(crate) fn compare_result(&self) -> Option<&filemar_fs::compare::CompareResult> {
        self.compare.as_ref().and_then(|r| r.get()).filter(|_| !self.is_cancelled())
    }

    /// Ended by Cancel.
    pub(crate) fn is_cancelled(&self) -> bool {
        self.outcome.as_ref().is_some_and(|o| o.cancelled)
    }

    /// How long it ran (until now while it runs).
    pub(crate) fn elapsed(&self) -> Duration {
        self.finished_at.unwrap_or_else(Instant::now).saturating_duration_since(self.started)
    }

    /// Paused by the user; a waiting task is held (it neither starts nor blocks others).
    pub(crate) fn is_paused(&self) -> bool {
        match &self.waiting {
            Some(w) => w.held,
            None => self.control.is_paused(),
        }
    }

    pub(crate) fn error_count(&self) -> usize {
        self.outcome.as_ref().map_or(0, |o| o.errors.len())
    }

    /// Bytes per second while copying, once measured.
    pub(crate) fn rate(&self) -> Option<f64> {
        (self.rate.bytes_per_sec > 0.0 && self.snapshot.phase == Phase::Running && !self.is_paused())
            .then_some(self.rate.bytes_per_sec)
    }

    /// Takes the progress, a new conflict and the outcome. Returns the outcome when the task has just finished.
    pub(super) fn poll(&mut self, now: Instant) -> Option<&OpOutcome> {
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
            return self.outcome.as_ref();
        }
        self.snapshot = self.progress.snapshot();
        // While the totals are still counted the fraction means nothing yet (and the bar never moves back).
        if !self.snapshot.indeterminate() {
            self.glide.set(self.snapshot.fraction(), now);
        }
        self.measure_rate(now);
        if let Some(c) = &mut self.conflict {
            c.poll_compare();
        } else if let Some(conflicts) = &self.conflicts {
            match conflicts.try_recv() {
                Ok(request) => {
                    self.conflict = Some(PendingConflict {
                        conflict: request.conflict,
                        reply: request.reply,
                        for_all: false,
                        compare: Compare::None,
                    });
                    self.wants_card = Some(now);
                }
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => {}
            }
        }
        if !self.job.as_ref().is_some_and(Job::is_finished) {
            return None;
        }
        let result = self.job.take().map(Job::wait).unwrap_or_default();
        self.undo = result.undo;
        self.snapshot = self.progress.snapshot();
        self.end(result.outcome, now);
        self.outcome.as_ref()
    }

    /// Takes `outcome` as the end of the task.
    fn end(&mut self, outcome: OpOutcome, now: Instant) {
        self.errors_text = outcome.errors_text();
        self.errors_shown = shown_errors(&outcome);
        self.conflict = None;
        self.finished_at = Some(now);
        // Failed items are shown even when the operation was quick or its card was hidden, and so is the answer of
        // a comparison.
        let show = !outcome.errors.is_empty() || self.kind == JobKind::Compare;
        self.wants_card = (!outcome.cancelled && show).then_some(now);
        self.outcome = Some(outcome);
    }

    fn measure_rate(&mut self, now: Instant) {
        let done = self.snapshot.done_bytes;
        match self.rate.at {
            Some((at, bytes)) if now.duration_since(at) >= RATE_WINDOW => {
                let secs = now.duration_since(at).as_secs_f64();
                let current = done.saturating_sub(bytes) as f64 / secs;
                // Smooth, but follow real changes within a few seconds.
                self.rate.bytes_per_sec = if self.rate.bytes_per_sec == 0.0 {
                    current
                } else {
                    0.6 * self.rate.bytes_per_sec + 0.4 * current
                };
                self.rate.at = Some((now, done));
            }
            Some(_) => {}
            None => self.rate.at = Some((now, done)),
        }
    }

    /// Pauses or resumes it; a waiting task is held or let go (the queue decides again, `Operations::toggle_pause`).
    pub(crate) fn toggle_pause(&mut self) {
        if let Some(w) = &mut self.waiting {
            w.held = !w.held;
            return;
        }
        if self.is_paused() {
            self.control.resume();
        } else {
            self.control.pause();
        }
        // Paused time does not count into the rate.
        self.rate.at = None;
    }

    /// Cancels it; a waiting task ends with the next poll.
    pub(crate) fn cancel(&mut self) {
        // Cancelling while a conflict waits: the dropped reply channel cancels the operation.
        if let Some(c) = self.conflict.take() {
            c.cancel_compare();
        }
        self.control.cancel();
    }

    /// Answers the pending conflict.
    pub(crate) fn decide(&mut self, resolution: Resolution) {
        if let Some(c) = self.conflict.take() {
            c.cancel_compare();
            let _ = c.reply.send(Decision { resolution, for_all: c.for_all });
        }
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

impl PendingConflict {
    /// Starts comparing the contents of both files on a worker (on this computer only).
    pub(crate) fn start_compare(&mut self, wake: &Wake) {
        if !self.conflict.local || !matches!(self.compare, Compare::None) {
            return;
        }
        let control = Control::new();
        let (tx, rx) = channel();
        let (a, b, c, wake) =
            (self.conflict.source.clone(), self.conflict.target.clone(), control.clone(), wake.clone());
        let spawned = std::thread::Builder::new().name("compare".into()).spawn(move || {
            let _ = tx.send(same_content(&a, &b, &c).map_err(|e| e.to_string()));
            let _ = wake.unbounded_send(());
        });
        self.compare = match spawned {
            Ok(_) => Compare::Running(control, rx),
            Err(e) => Compare::Done(Err(e.to_string())),
        };
    }

    pub(super) fn is_comparing(&self) -> bool {
        matches!(self.compare, Compare::Running(..))
    }

    fn poll_compare(&mut self) {
        if let Compare::Running(_, rx) = &self.compare {
            match rx.try_recv() {
                Ok(result) => self.compare = Compare::Done(result),
                Err(TryRecvError::Disconnected) => self.compare = Compare::Done(Err(t("ops.comparison_failed").into())),
                Err(TryRecvError::Empty) => {}
            }
        }
    }

    fn cancel_compare(&self) {
        if let Compare::Running(control, _) = &self.compare {
            control.cancel();
        }
    }
}
