//! One operation as the UI sees it: its texts and drives, where it is in its life ([`TaskStage`]: waiting in the
//! queue, running, ended), its progress ([`TaskProgress`]), the conflicts the user decides ([`TaskConflicts`]) and
//! where its card is ([`TaskCard`]). The cards and the jobs view read the one [`TaskPhase`] it is in.

use super::queue::{SHOW_WAITING_AFTER, Waiting};
use super::spec::{JobSpec, TaskText};
use super::task_card::TaskCard;
use super::task_conflicts::{PendingConflict, TaskConflicts};
use super::task_progress::TaskProgress;
use filemar_core::job::Job;
use filemar_core::session::WindowId;
use filemar_core::undo::UndoEntry;
use filemar_fs::control::Control;
use filemar_fs::transfer::DriveKey;
use filemar_fs::transfer::JobId;
use filemar_fs::transfer::{ConflictRequest, OpCause, OpContext, OpError, OpOutcome, QueueState, Resolution};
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
    stage: TaskStage,
    /// Pauses, resumes and cancels it (the job's own once it runs).
    control: Control,
    progress: TaskProgress,
    conflicts: TaskConflicts,
    card: TaskCard,
}

/// Where a task is in its life.
enum TaskStage {
    /// In the queue, without a worker yet: what starts it, and what it waits for.
    Waiting(Waiting),
    Running(Job),
    Ended(Ended),
}

/// How a finished operation ended.
pub(crate) struct Ended {
    pub(crate) outcome: OpOutcome,
}

impl Ended {
    pub(crate) fn ending(&self) -> Ending {
        match self.outcome.errors.len() {
            _ if self.outcome.cancelled => Ending::Cancelled,
            0 => Ending::Done,
            n => Ending::Failed(n),
        }
    }
}

/// How a finished operation ended, as its card and its record show it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ending {
    Done,
    /// With this many failed items.
    Failed(usize),
    Cancelled,
}

/// What a task is doing, as the cards and the jobs view show it.
pub(crate) enum TaskPhase<'a> {
    /// In the queue; `held` by the user (it neither starts nor blocks others).
    Waiting {
        held: bool,
    },
    Running,
    Paused,
    /// Running, and waiting for the user's decision on a conflict.
    Asking(&'a PendingConflict),
    Finished(Ending),
}

impl TaskPhase<'_> {
    /// How it ended (`None` while it runs or waits).
    pub(crate) fn ending(&self) -> Option<Ending> {
        match self {
            TaskPhase::Finished(ending) => Some(*ending),
            TaskPhase::Waiting { .. } | TaskPhase::Running | TaskPhase::Paused | TaskPhase::Asking(_) => None,
        }
    }

    /// Paused, or held in the queue.
    pub(crate) fn is_paused(&self) -> bool {
        matches!(self, TaskPhase::Paused | TaskPhase::Waiting { held: true })
    }
}

/// What a poll found.
pub(super) enum Polled {
    /// It goes on (or had already ended).
    Continues,
    /// It has just ended, with its undo step for the window that started it.
    Ended { undo: Option<UndoEntry> },
}

impl Task {
    /// A task waiting in the queue, or whose job runs from now on.
    pub(super) fn new(
        id: JobId,
        origin: WindowId,
        text: TaskText,
        drives: Vec<DriveKey>,
        conflicts: Option<Receiver<ConflictRequest>>,
        start: Start,
    ) -> Self {
        if let Some(result) = &text.compare {
            crate::compared::register(id, result);
        }
        let mut progress = TaskProgress::new();
        let (stage, control) = match start {
            Start::Queued(waiting) => (TaskStage::Waiting(*waiting), Control::new()),
            Start::Now(job) => {
                progress.restart(job.progress());
                let control = job.control().clone();
                (TaskStage::Running(job), control)
            }
        };
        Self {
            id,
            origin: Some(origin),
            text,
            drives,
            stage,
            control,
            progress,
            conflicts: TaskConflicts::new(conflicts),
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

    /// What it is doing.
    pub(crate) fn phase(&self) -> TaskPhase<'_> {
        match &self.stage {
            TaskStage::Waiting(w) => TaskPhase::Waiting { held: w.held() },
            TaskStage::Ended(ended) => TaskPhase::Finished(ended.ending()),
            TaskStage::Running(_) => match self.conflicts.pending() {
                Some(pending) => TaskPhase::Asking(pending),
                None if self.control.is_paused() => TaskPhase::Paused,
                None => TaskPhase::Running,
            },
        }
    }

    /// How it ended (`None` while it runs or waits).
    pub(crate) fn ended(&self) -> Option<&Ended> {
        match &self.stage {
            TaskStage::Ended(ended) => Some(ended),
            TaskStage::Waiting(_) | TaskStage::Running(_) => None,
        }
    }

    /// Its turn in the queue came: `spawn` starts its job, which runs from now on. A job that could not start ends
    /// the task with the reason as its one error. Nothing when it does not wait.
    pub(super) fn start_waiting(&mut self, spawn: impl FnOnce(JobSpec, OpContext) -> std::io::Result<Job>) {
        if !self.is_waiting() {
            return;
        }
        let TaskStage::Waiting(waiting) = self.take_stage() else { return };
        let (spec, ctx) = waiting.into_job();
        match spawn(spec, ctx) {
            Ok(job) => {
                self.control = job.control().clone();
                self.progress.restart(job.progress());
                self.stage = TaskStage::Running(job);
            }
            Err(e) => {
                let error = OpError::whole(OpCause::CannotStart(e.into()));
                self.end(OpOutcome { errors: vec![error], ..OpOutcome::default() }, Instant::now());
            }
        }
    }

    /// Still in the queue: no worker yet.
    pub(crate) fn is_waiting(&self) -> bool {
        matches!(self.stage, TaskStage::Waiting(_))
    }

    /// What it waits for in the queue.
    pub(crate) fn waiting(&self) -> Option<&Waiting> {
        match &self.stage {
            TaskStage::Waiting(w) => Some(w),
            TaskStage::Running(_) | TaskStage::Ended(_) => None,
        }
    }

    pub(super) fn waiting_mut(&mut self) -> Option<&mut Waiting> {
        match &mut self.stage {
            TaskStage::Waiting(w) => Some(w),
            TaskStage::Running(_) | TaskStage::Ended(_) => None,
        }
    }

    /// Takes the stage out to move from it; every caller puts the next one in at once.
    fn take_stage(&mut self) -> TaskStage {
        std::mem::replace(&mut self.stage, TaskStage::Ended(Ended { outcome: OpOutcome::default() }))
    }

    /// The task as the queue sees it.
    pub(crate) fn queue_state(&self) -> QueueState {
        match self.phase() {
            TaskPhase::Finished(_) => QueueState::Finished,
            TaskPhase::Waiting { held: true } => QueueState::Held,
            TaskPhase::Waiting { held: false } => QueueState::Waiting,
            TaskPhase::Paused => QueueState::Paused,
            TaskPhase::Running | TaskPhase::Asking(_) => QueueState::Running,
        }
    }

    /// "Copying 3 items to “Documents”" while running, "Copied …" afterwards (a cancelled one keeps its running
    /// title).
    pub(crate) fn title(&self) -> &str {
        match self.phase() {
            TaskPhase::Finished(Ending::Done | Ending::Failed(_)) => &self.text.done,
            _ => &self.text.running,
        }
    }

    pub(crate) fn is_finished(&self) -> bool {
        matches!(self.stage, TaskStage::Ended(_))
    }

    /// The result of a finished comparison.
    pub(crate) fn compare_result(&self) -> Option<&filemar_fs::compare::CompareResult> {
        self.text.compare.as_ref().and_then(|r| r.get()).filter(|_| !self.is_cancelled())
    }

    /// Ended by Cancel.
    pub(crate) fn is_cancelled(&self) -> bool {
        matches!(self.phase(), TaskPhase::Finished(Ending::Cancelled))
    }

    /// Paused by the user; a waiting task is held (it neither starts nor blocks others).
    pub(crate) fn is_paused(&self) -> bool {
        self.phase().is_paused()
    }

    pub(crate) fn error_count(&self) -> usize {
        self.ended().map_or(0, |e| e.outcome.errors.len())
    }

    /// Something for the poll task: it runs, it waits and was cancelled, counts or has its card still to come, or a
    /// content comparison is pending.
    pub(super) fn needs_poll(&self) -> bool {
        let stage = match &self.stage {
            TaskStage::Running(_) => true,
            TaskStage::Waiting(w) => self.control.is_cancelled() || w.is_counting() || !self.card.auto_shown(),
            TaskStage::Ended(_) => false,
        };
        stage || self.conflicts.is_comparing()
    }

    /// A task running or waiting this long wants its card once (the user sees that it takes long or waits).
    pub(super) fn show_card_if_long(&mut self, now: Instant) {
        if self.card.auto_shown() {
            return;
        }
        let long = match &self.stage {
            TaskStage::Waiting(w) => now.duration_since(w.since()) >= SHOW_WAITING_AFTER,
            TaskStage::Running(_) => now.duration_since(self.progress.started()) >= AUTO_SHOW_AFTER,
            TaskStage::Ended(_) => false,
        };
        if long {
            self.card.show_once(now);
        }
    }

    /// Takes the progress, a new conflict and the outcome.
    pub(super) fn poll(&mut self, now: Instant) -> Polled {
        match &mut self.stage {
            TaskStage::Ended(_) => Polled::Continues,
            TaskStage::Waiting(waiting) if !self.control.is_cancelled() => {
                waiting.poll_count();
                Polled::Continues
            }
            TaskStage::Waiting(waiting) => {
                // Cancelled before it started: it ends without having done anything.
                waiting.stop_count();
                self.end(OpOutcome { cancelled: true, ..OpOutcome::default() }, now);
                Polled::Ended { undo: None }
            }
            TaskStage::Running(job) => {
                let finished = job.is_finished();
                self.progress.poll(now);
                if self.conflicts.poll() {
                    self.card.want(Some(now));
                }
                if !finished {
                    return Polled::Continues;
                }
                let TaskStage::Running(job) = self.take_stage() else { return Polled::Continues };
                let result = job.wait();
                self.progress.refresh();
                self.end(result.outcome, now);
                Polled::Ended { undo: result.undo }
            }
        }
    }

    /// Takes `outcome` as the end of the task.
    fn end(&mut self, outcome: OpOutcome, now: Instant) {
        self.conflicts.clear();
        self.progress.finish(now);
        // Failed items are shown even when the operation was quick or its card was hidden, and so is the answer of
        // a comparison.
        let show = !outcome.errors.is_empty() || self.text.kind.keeps_card();
        self.card.want((!outcome.cancelled && show).then_some(now));
        self.stage = TaskStage::Ended(Ended { outcome });
    }

    /// Pauses or resumes it; a waiting task is held or let go (the queue decides again, `Operations::toggle_pause`).
    pub(super) fn toggle_pause(&mut self) {
        match &mut self.stage {
            TaskStage::Waiting(w) => w.toggle_held(),
            TaskStage::Running(_) => {
                if self.control.is_paused() {
                    self.control.resume();
                } else {
                    self.control.pause();
                }
                self.progress.restart_rate();
            }
            TaskStage::Ended(_) => {}
        }
    }

    /// Cancels it; a waiting task ends with the next poll.
    pub(super) fn cancel(&mut self) {
        // Cancelling while a conflict waits or is on its way: the dropped reply channel cancels the operation.
        self.conflicts.close();
        self.control.cancel();
    }

    /// Answers the pending conflict.
    pub(super) fn decide(&mut self, resolution: Resolution) {
        self.conflicts.decide(resolution);
    }
}

/// How a new task starts.
pub(super) enum Start {
    /// It waits in the queue.
    Queued(Box<Waiting>),
    /// Its job was started.
    Now(Job),
}
