//! A background job of the operations panel: one worker thread with a [`Control`], shared [`Progress`], an
//! [`OpOutcome`] with its errors, and the undo entry the job produced. Copy, move, trash and delete
//! ([`start`](super::start)) are one kind of job; compress, extract, links, new items, attributes and renames are the
//! others. The work runs as a closure, so the UI layer can also run jobs that need the platform.

use super::{OpError, OpOutcome, Phase, Progress};
use crate::control::Control;
use crate::undo::UndoEntry;
use std::path::PathBuf;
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
    /// A result whose undo entry is built from `outcome`'s created items.
    pub fn created(outcome: OpOutcome) -> JobResult {
        let undo = (!outcome.created.is_empty()).then(|| UndoEntry::Created { paths: outcome.created.clone() });
        JobResult { outcome, undo }
    }
}

/// A running job.
pub struct Job {
    pub control: Control,
    pub progress: Arc<Progress>,
    end: Arc<Mutex<End>>,
    thread: Option<JoinHandle<()>>,
}

/// The end of a job: its result once the work returned (`None` after a crash), and who hears of it.
#[derive(Default)]
struct End {
    finished: bool,
    result: Option<JobResult>,
    notify: Option<Box<dyn FnOnce() + Send>>,
}

/// Ends the job when the worker leaves its closure, also by a panic (then without a result).
struct EndGuard(Arc<Mutex<End>>, Option<JobResult>);

impl Drop for EndGuard {
    fn drop(&mut self) {
        let notify = {
            let mut end = self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            end.finished = true;
            end.result = self.1.take();
            end.notify.take()
        };
        if let Some(notify) = notify {
            notify();
        }
    }
}

impl Job {
    /// Runs `work` on a new thread named `name`. The phase starts as [`Phase::Scanning`]; when `work` returns, the
    /// outcome's `cancelled` flag and the final phase are set from the control.
    pub fn spawn(
        name: &str,
        work: impl FnOnce(&Control, &Progress) -> JobResult + Send + 'static,
    ) -> std::io::Result<Job> {
        let control = Control::new();
        let progress = Arc::new(Progress::default());
        let end = Arc::new(Mutex::new(End::default()));
        let thread = {
            let (control, progress, end) = (control.clone(), progress.clone(), end.clone());
            std::thread::Builder::new().name(format!("filemar {name}")).spawn(move || {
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
        if end.finished {
            drop(end);
            notify();
        } else {
            end.notify = Some(Box::new(notify));
        }
    }

    pub fn is_finished(&self) -> bool {
        self.lock().finished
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
        self.lock().result.take().unwrap_or_else(|| JobResult {
            outcome: OpOutcome {
                errors: vec![OpError { path: PathBuf::new(), message: crate::i18n::t("The operation crashed").into() }],
                ..Default::default()
            },
            undo: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_reports_its_result_and_cancellation() {
        let job = Job::spawn("test", |control, progress| {
            progress.set_totals(0, 1);
            progress.add_items(1);
            control.cancel();
            JobResult::created(OpOutcome { created: vec!["x".into()], ..Default::default() })
        })
        .unwrap();
        let progress = job.progress.clone();
        let result = job.wait();
        assert!(result.outcome.cancelled);
        assert_eq!(result.undo, Some(UndoEntry::Created { paths: vec!["x".into()] }));
        assert_eq!(progress.phase(), Phase::Cancelled);
    }

    /// The end is announced once the result is there: whoever the notification wakes finds the job finished.
    #[test]
    fn the_end_wakes_with_the_result_ready() {
        let (tx, rx) = std::sync::mpsc::channel();
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let job = Job::spawn("test", move |_, _| {
            let _ = wait.recv();
            JobResult::created(OpOutcome { created: vec!["x".into()], ..Default::default() })
        })
        .unwrap();
        let job = Arc::new(Mutex::new(Some(job)));
        let seen = job.clone();
        job.lock().unwrap().as_ref().unwrap().on_end(move || {
            let finished = seen.lock().unwrap().as_ref().is_some_and(Job::is_finished);
            let _ = tx.send(finished);
        });
        go.send(()).unwrap();
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(5)), Ok(true));
        let job = job.lock().unwrap().take().unwrap();
        assert_eq!(job.wait().undo, Some(UndoEntry::Created { paths: vec!["x".into()] }));
        // Asked after the end: told at once.
        let done = Job::spawn("test", |_, _| JobResult::default()).unwrap();
        while !done.is_finished() {
            std::thread::yield_now();
        }
        let (tx, rx) = std::sync::mpsc::channel();
        done.on_end(move || tx.send(()).unwrap());
        assert!(rx.try_recv().is_ok());
    }

    #[test]
    fn a_crashed_job_reports_an_error() {
        let job = Job::spawn("test", |_, _| panic!("boom")).unwrap();
        assert_eq!(job.wait().outcome.errors.len(), 1);
    }
}
