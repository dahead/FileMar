//! A background job of the operations panel: one worker thread with a [`Control`], shared [`Progress`], an
//! [`OpOutcome`] with its errors, and the undo entry the job produced. Copy, move, trash and delete
//! ([`start`](super::start)) are one kind of job; compress, extract, links, new items, attributes and renames are the
//! others. The work runs as a closure, so the UI layer can also run jobs that need the platform.

use super::{OpError, OpOutcome, Phase, Progress};
use crate::control::Control;
use crate::undo::UndoEntry;
use std::path::PathBuf;
use std::sync::Arc;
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
    thread: Option<JoinHandle<JobResult>>,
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
        let thread = {
            let (control, progress) = (control.clone(), progress.clone());
            std::thread::Builder::new().name(format!("filemar {name}")).spawn(move || {
                progress.set_phase(Phase::Scanning);
                let mut result = work(&control, &progress);
                result.outcome.cancelled |= control.is_cancelled();
                progress.set_phase(if result.outcome.cancelled { Phase::Cancelled } else { Phase::Done });
                result
            })?
        };
        Ok(Job { control, progress, thread: Some(thread) })
    }

    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// Waits for the end of the job. A crashed job reports one error.
    pub fn wait(mut self) -> JobResult {
        let thread = self.thread.take().expect("joined once");
        thread.join().unwrap_or_else(|_| JobResult {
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

    #[test]
    fn a_crashed_job_reports_an_error() {
        let job = Job::spawn("test", |_, _| panic!("boom")).unwrap();
        assert_eq!(job.wait().outcome.errors.len(), 1);
    }
}
