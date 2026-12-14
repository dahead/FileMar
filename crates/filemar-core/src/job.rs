//! A background job of the operations panel: one worker thread with a [`Control`], shared [`Progress`], an
//! [`OpOutcome`] with its errors, and the undo entry the job produced. Copy, move, trash and delete
//! ([`start`]) are one kind of job; compress, extract, links, new items, attributes and renames are the
//! others. The work runs as a closure, so the UI layer can also run jobs that need the platform.

use crate::undo::UndoEntry;
use filemar_fs::control::Control;
use filemar_fs::transfer::{self, JobKind, OpCause, OpContext, OpError, OpOutcome, OpRequest, Phase, Progress};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

/// What a finished job hands back.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JobResult {
    pub outcome: OpOutcome,
    /// The step that reverts what the job did (`None`: nothing to undo, or not undoable).
    pub undo: Option<UndoEntry>,
}

impl JobResult {
    /// A result whose undo entry is built from `outcome`'s created items (links, archives, extracted files: undone
    /// by moving them to the trash).
    pub fn created(outcome: OpOutcome) -> JobResult {
        let paths = || outcome.created.iter().map(filemar_fs::path::LocalPath::from_system).collect();
        let undo = (!outcome.created.is_empty()).then(|| UndoEntry::Created { paths: paths() });
        JobResult { outcome, undo }
    }
}

/// Starts `request` as a job; its undo entry comes from [`UndoEntry::from_outcome`], none
/// when a server is involved (nothing on a server can be restored).
pub fn start(request: OpRequest, ctx: OpContext) -> std::io::Result<Job> {
    let server = request.involves_server();
    Job::spawn(JobKind::Op(request.kind()), move |control, progress| {
        let outcome = transfer::run(&request, &ctx, control, progress);
        let undo = if server { None } else { UndoEntry::from_outcome(request.kind(), &outcome) };
        JobResult { outcome, undo }
    })
}

/// A running job.
pub struct Job {
    control: Control,
    progress: Arc<Progress>,
    end: Arc<Mutex<End>>,
    thread: Option<JoinHandle<()>>,
}

/// Where a job is: running (with whoever hears of its end), done with its result, or crashed (its worker
/// panicked).
enum End {
    Running { notify: Option<Box<dyn FnOnce() + Send>> },
    Done(JobResult),
    Crashed,
}

impl End {
    fn is_over(&self) -> bool {
        !matches!(self, End::Running { .. })
    }
}

/// Ends the job when the worker leaves its closure, also by a panic (then as crashed).
struct EndGuard(Arc<Mutex<End>>, Option<JobResult>);

impl Drop for EndGuard {
    fn drop(&mut self) {
        let over = self.1.take().map_or(End::Crashed, End::Done);
        let before = std::mem::replace(&mut *self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner), over);
        if let End::Running { notify: Some(notify) } = before {
            notify();
        }
    }
}

impl Job {
    /// Runs `work` on a new thread named after `kind`. The phase starts as [`Phase::Scanning`]; when `work` returns, the
    /// outcome's `cancelled` flag and the final phase are set from the control.
    pub fn spawn(
        kind: JobKind,
        work: impl FnOnce(&Control, &Progress) -> JobResult + Send + 'static,
    ) -> std::io::Result<Job> {
        Job::spawn_under(kind, Control::new(), work)
    }

    /// [`Job::spawn`] under `control`, which the caller shares: cancelling it there cancels the job, and the job's
    /// Cancel cancels it there (a search the list that shows its hits can also stop).
    pub fn spawn_under(
        kind: JobKind,
        control: Control,
        work: impl FnOnce(&Control, &Progress) -> JobResult + Send + 'static,
    ) -> std::io::Result<Job> {
        let progress = Arc::new(Progress::default());
        let end = Arc::new(Mutex::new(End::Running { notify: None }));
        let thread = {
            let (control, progress, end) = (control.clone(), progress.clone(), end.clone());
            std::thread::Builder::new().name(format!("filemar {}", kind.name())).spawn(move || {
                let mut guard = EndGuard(end, None);
                progress.set_phase(Phase::Scanning);
                let mut result = work(&control, &progress);
                result.outcome.cancelled |= control.is_cancelled();
                progress.set_phase(if result.outcome.cancelled { Phase::Cancelled } else { Phase::Done });
                guard.1 = Some(result);
            })?
        };
        Ok(Job { control, progress, end, thread: Some(thread) })
    }

    /// Calls `notify` (on the worker thread) as soon as the job has finished, or at once when it already has.
    /// [`Job::is_finished`] is true by then, so whoever `notify` wakes finds the result. Replaces an earlier one.
    pub fn on_end(&self, notify: impl FnOnce() + Send + 'static) {
        let mut end = self.lock();
        match &mut *end {
            End::Running { notify: slot } => *slot = Some(Box::new(notify)),
            End::Done(_) | End::Crashed => {
                drop(end);
                notify();
            }
        }
    }

    /// Pauses, resumes and cancels the job.
    pub fn control(&self) -> &Control {
        &self.control
    }

    /// The job's progress, shared with its worker.
    pub fn progress(&self) -> &Arc<Progress> {
        &self.progress
    }

    pub fn is_finished(&self) -> bool {
        self.lock().is_over()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, End> {
        self.end.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Waits for the end of the job. A crashed job reports one error.
    pub fn wait(mut self) -> JobResult {
        if !self.is_finished()
            && let Some(thread) = self.thread.take()
        {
            let _ = thread.join();
        }
        match std::mem::replace(&mut *self.lock(), End::Crashed) {
            End::Done(result) => result,
            End::Running { .. } | End::Crashed => JobResult {
                outcome: OpOutcome { errors: vec![OpError::whole(OpCause::Crashed)], ..Default::default() },
                undo: None,
            },
        }
    }
}
