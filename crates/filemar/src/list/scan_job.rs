//! The mechanics every view's background scan shares: what the scan is for (`source`), the running job and patch
//! with their cancel handles, the run id that drops results of older runs, and the running totals. Dropping it (a
//! closed tab) cancels what still runs.

use super::content::BuiltStamp;
use filemar_fs::control::Control;
use filemar_fs::usage::ScanProgress;

pub(in crate::list) struct ScanJob<S> {
    /// What the running or last scan is for.
    source: Option<S>,
    job: Option<Control>,
    patch: Option<Control>,
    /// Counts the runs started; results of an older one are dropped.
    run: u64,
    progress: Option<ScanProgress>,
}

impl<S> Default for ScanJob<S> {
    fn default() -> Self {
        Self { source: None, job: None, patch: None, run: 0, progress: None }
    }
}

impl<S: Copy + PartialEq> ScanJob<S> {
    pub(super) fn source(&self) -> Option<S> {
        self.source
    }

    /// Whether the result (being) made is for `source`.
    pub(super) fn fits(&self, source: S) -> bool {
        self.source == Some(source)
    }

    pub(super) fn set_source(&mut self, source: Option<S>) {
        self.source = source;
    }

    pub(super) fn running(&self) -> bool {
        self.job.is_some()
    }

    /// The running job's totals so far.
    pub(super) fn progress(&self) -> Option<ScanProgress> {
        self.job.as_ref().map(|_| self.progress.unwrap_or_default())
    }

    pub(super) fn set_progress(&mut self, progress: ScanProgress) {
        self.progress = Some(progress);
    }

    /// The current run: results sent with another one are dropped.
    pub(super) fn run(&self) -> u64 {
        self.run
    }

    /// Cancels the running job and patch and begins a new run; the source stays until set.
    pub(super) fn restart(&mut self) {
        for old in [self.job.take(), self.patch.take()].into_iter().flatten() {
            old.cancel();
        }
        self.run += 1;
        self.progress = None;
    }

    /// Starts the job of the current run: returns its run id and cancel handle.
    pub(super) fn start(&mut self) -> (u64, Control) {
        let control = Control::new();
        self.job = Some(control.clone());
        (self.run, control)
    }

    /// Cancels a running patch and starts a new one in a new run (the job keeps running).
    pub(super) fn start_patch(&mut self) -> (u64, Control) {
        if let Some(old) = self.patch.take() {
            old.cancel();
        }
        self.run += 1;
        let control = Control::new();
        self.patch = Some(control.clone());
        (self.run, control)
    }

    /// The job's or patch's result arrived.
    pub(super) fn finish(&mut self) {
        (self.job, self.patch, self.progress) = (None, None, None);
    }

    /// The patch ended without a result.
    pub(super) fn finish_patch(&mut self) {
        self.patch = None;
    }

    /// Stops a running job and patch, dropping their results on the way; a stopped job forgets its source, so the
    /// scan starts again when asked. Returns whether a patch was stopped.
    pub(super) fn stop(&mut self) -> bool {
        let (job, patch) = (self.job.take(), self.patch.take());
        if job.is_none() && patch.is_none() {
            return false;
        }
        (self.run, self.progress) = (self.run + 1, None);
        if let Some(job) = job {
            job.cancel();
            self.source = None;
        }
        patch.inspect(Control::cancel).is_some()
    }
}

impl<S> Drop for ScanJob<S> {
    fn drop(&mut self) {
        for c in [self.job.take(), self.patch.take()].into_iter().flatten() {
            c.cancel();
        }
    }
}

/// What a tree or table of the drawn views is for: read from disk (for which refresh), or taken from the list of a
/// load. `List` holds `FileList::built_stamp`: a refresh that brings other items changes it, and so do a search's
/// hits.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::list) enum Source {
    Disk { refreshes: u64 },
    List { generation: BuiltStamp },
}

impl Source {
    pub(super) fn of(local: bool, generation: BuiltStamp, refreshes: u64) -> Self {
        if local { Source::Disk { refreshes } } else { Source::List { generation } }
    }
}
