//! One operation as the UI sees it: the running job, its progress snapshot, transfer rate, a pending conflict with
//! the optional content comparison, and the outcome and undo step once it has finished.

use super::Wake;
use super::progress::Glide;
use super::spec::TaskText;
use filemar_core::control::Control;
use filemar_core::file_ops::{
    Conflict, ConflictRequest, Decision, Job, OpOutcome, Phase, Progress, ProgressSnapshot, Resolution, same_content,
};
use filemar_core::i18n::t;
use filemar_core::undo::UndoEntry;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

/// The transfer rate is re-measured after this long (longer = calmer numbers).
const RATE_WINDOW: Duration = Duration::from_millis(1000);

pub struct Task {
    pub id: u64,
    /// Session id of the window that started the operation (its undo stack gets the result).
    pub origin: String,
    /// "Copying 3 items to “Documents”" while running, "Copied …" afterwards.
    title_running: String,
    title_done: String,
    /// Where the items come from (and go to), secondary text.
    pub detail: String,
    pub control: Control,
    progress: Arc<Progress>,
    job: Option<Job>,
    /// Conflicts the user decides (`None`: the operation's policy answers them).
    conflicts: Option<Receiver<ConflictRequest>>,
    pub conflict: Option<PendingConflict>,
    /// Collapsed or expanded by the user (`None`: automatic, see [`Task::is_collapsed`]).
    pub collapsed: Option<bool>,
    pub outcome: Option<OpOutcome>,
    /// The finished operation's undo step, until the operations hand it to the window.
    pub(super) undo: Option<UndoEntry>,
    /// Errors as "path: message" lines (selectable and copyable), built once at the end.
    pub errors_text: String,
    pub snapshot: ProgressSnapshot,
    pub started: Instant,
    rate: Rate,
    /// The error list is expanded.
    pub errors_open: bool,
    /// Folders the operation changes (target and the sources' folders): lists showing them reload when it ends.
    pub folders: Vec<PathBuf>,
    /// The progress bar's shown value, gliding to the reported one.
    pub glide: Glide,
    /// The panel was opened for this task because it took long (once per task).
    pub(super) auto_opened: bool,
    /// Since when the task wants the panel to be shown (long-running or a new conflict), until a window shows it.
    pub(super) wants_panel: Option<Instant>,
    /// A plugin started it; it hears the progress and the result.
    pub(super) owner: Option<super::PluginOwner>,
    /// When the owning plugin last heard the progress, and the (bytes, items) done then.
    pub(super) progress_sent: Option<(Instant, (u64, u64))>,
}

/// A conflict waiting for the user's decision.
pub struct PendingConflict {
    pub conflict: Conflict,
    reply: Sender<Decision>,
    /// "Apply to all remaining conflicts" check box.
    pub for_all: bool,
    pub compare: Compare,
}

/// Content comparison of two files with the same size.
pub enum Compare {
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
    pub(super) fn new(
        id: u64,
        origin: String,
        text: TaskText,
        job: Job,
        conflicts: Option<Receiver<ConflictRequest>>,
    ) -> Self {
        Self {
            id,
            origin,
            title_running: text.running,
            title_done: text.done,
            detail: text.detail,
            control: job.control.clone(),
            progress: job.progress.clone(),
            snapshot: job.progress.snapshot(),
            job: Some(job),
            conflicts,
            conflict: None,
            collapsed: None,
            outcome: None,
            undo: None,
            errors_text: String::new(),
            started: Instant::now(),
            rate: Rate::default(),
            errors_open: false,
            folders: text.folders,
            glide: Glide::default(),
            auto_opened: false,
            wants_panel: None,
            owner: None,
            progress_sent: None,
        }
    }

    pub fn title(&self) -> &str {
        if self.is_finished() { &self.title_done } else { &self.title_running }
    }

    pub fn is_finished(&self) -> bool {
        self.outcome.is_some()
    }

    /// The progress right now (the snapshot is only taken when the operations are polled).
    pub fn progress_now(&self) -> ProgressSnapshot {
        self.progress.snapshot()
    }

    /// Whether the card shows one line only: as the user chose, else finished without errors. A pending conflict
    /// always shows (it needs a decision).
    pub fn is_collapsed(&self) -> bool {
        self.conflict.is_none() && self.collapsed.unwrap_or(self.is_finished() && self.error_count() == 0)
    }

    pub fn is_paused(&self) -> bool {
        self.control.is_paused()
    }

    pub fn error_count(&self) -> usize {
        self.outcome.as_ref().map_or(0, |o| o.errors.len())
    }

    /// Progress of this operation (0..=1), by bytes where known, else by items.
    pub fn fraction(&self) -> f32 {
        let s = &self.snapshot;
        let (done, total) =
            if s.total_bytes > 0 { (s.done_bytes, s.total_bytes) } else { (s.done_items, s.total_items) };
        if total == 0 { 0.0 } else { (done as f64 / total as f64).min(1.0) as f32 }
    }

    /// Bytes per second while copying, once measured.
    pub fn rate(&self) -> Option<f64> {
        (self.rate.bytes_per_sec > 0.0 && self.snapshot.phase == Phase::Running && !self.is_paused())
            .then_some(self.rate.bytes_per_sec)
    }

    /// Takes the progress, a new conflict and the outcome. Returns the outcome when the task has just finished.
    pub(super) fn poll(&mut self, now: Instant) -> Option<&OpOutcome> {
        if self.is_finished() {
            return None;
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
                    self.wants_panel = Some(now);
                }
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => {}
            }
        }
        if !self.job.as_ref().is_some_and(Job::is_finished) {
            return None;
        }
        let result = self.job.take().map(Job::wait).unwrap_or_default();
        let outcome = result.outcome;
        self.undo = result.undo;
        self.snapshot = self.progress.snapshot();
        self.errors_text = outcome.errors_text();
        self.conflict = None;
        self.wants_panel = None;
        self.outcome = Some(outcome);
        self.outcome.as_ref()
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

    pub fn toggle_pause(&mut self) {
        if self.is_paused() {
            self.control.resume();
        } else {
            self.control.pause();
        }
        // Paused time does not count into the rate.
        self.rate.at = None;
    }

    pub fn cancel(&mut self) {
        // Cancelling while a conflict waits: the dropped reply channel cancels the operation.
        if let Some(c) = self.conflict.take() {
            c.cancel_compare();
        }
        self.control.cancel();
    }

    /// Answers the pending conflict.
    pub fn decide(&mut self, resolution: Resolution) {
        if let Some(c) = self.conflict.take() {
            c.cancel_compare();
            let _ = c.reply.send(Decision { resolution, for_all: c.for_all });
        }
    }
}

impl PendingConflict {
    /// Starts comparing the contents of both files on a worker.
    pub fn start_compare(&mut self, wake: &Wake) {
        if !matches!(self.compare, Compare::None) {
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
                Err(TryRecvError::Disconnected) => self.compare = Compare::Done(Err(t("Comparison failed").into())),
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
