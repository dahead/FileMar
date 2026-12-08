//! The mechanics every view's background scan shares: what the scan is for (`source`), the running job and patch
//! with their cancel handles, the run ([`RunId`]) that drops results of older runs, and the running totals. Dropping
//! it (a closed tab) cancels what still runs.

use super::core::BuiltStamp;
use filemar_fs::control::Control;
use filemar_fs::usage::ScanProgress;

/// One run of a view's scan, counted up with every start and stop: a worker sends its results with the run it was
/// started in ([`OfRun`]), and the view drops those of a run that is no longer the job's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RunId(u64);

impl RunId {
    fn next(self) -> RunId {
        RunId(self.0 + 1)
    }
}

/// A worker's message with the run that made it.
pub struct OfRun<M> {
    pub run: RunId,
    pub msg: M,
}

pub struct ScanJob<S> {
    /// What the running or last scan is for.
    source: Option<S>,
    job: Option<Control>,
    patch: Option<Control>,
    /// The current run; results of an older one are dropped.
    run: RunId,
    progress: Option<ScanProgress>,
}

impl<S> Default for ScanJob<S> {
    fn default() -> Self {
        Self { source: None, job: None, patch: None, run: RunId::default(), progress: None }
    }
}

impl<S: Copy + PartialEq> ScanJob<S> {
    pub fn source(&self) -> Option<S> {
        self.source
    }

    /// Whether the result (being) made is for `source`.
    pub fn fits(&self, source: S) -> bool {
        self.source == Some(source)
    }

    pub fn set_source(&mut self, source: Option<S>) {
        self.source = source;
    }

    pub fn running(&self) -> bool {
        self.job.is_some()
    }

    /// The running job's totals so far.
    pub fn progress(&self) -> Option<ScanProgress> {
        self.job.as_ref().map(|_| self.progress.unwrap_or_default())
    }

    pub fn set_progress(&mut self, progress: ScanProgress) {
        self.progress = Some(progress);
    }

    /// The current run: results sent with another one are dropped.
    pub fn run(&self) -> RunId {
        self.run
    }

    /// Cancels the running job and patch and begins a new run; the source stays until set.
    pub fn restart(&mut self) {
        for old in [self.job.take(), self.patch.take()].into_iter().flatten() {
            old.cancel();
        }
        self.run = self.run.next();
        self.progress = None;
    }

    /// Starts the job of the current run: returns the run and the job's cancel handle.
    pub fn start(&mut self) -> (RunId, Control) {
        let control = Control::new();
        self.job = Some(control.clone());
        (self.run, control)
    }

    /// Cancels a running patch and starts a new one in a new run (the job keeps running).
    pub fn start_patch(&mut self) -> (RunId, Control) {
        if let Some(old) = self.patch.take() {
            old.cancel();
        }
        self.run = self.run.next();
        let control = Control::new();
        self.patch = Some(control.clone());
        (self.run, control)
    }

    /// The job's or patch's result arrived.
    pub fn finish(&mut self) {
        (self.job, self.patch, self.progress) = (None, None, None);
    }

    /// The patch ended without a result.
    pub fn finish_patch(&mut self) {
        self.patch = None;
    }

    /// Stops a running job and patch, dropping their results on the way; a stopped job forgets its source, so the
    /// scan starts again when asked. Returns whether a patch was stopped.
    pub fn stop(&mut self) -> bool {
        let (job, patch) = (self.job.take(), self.patch.take());
        if job.is_none() && patch.is_none() {
            return false;
        }
        (self.run, self.progress) = (self.run.next(), None);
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
pub enum Source {
    Disk { refreshes: u64 },
    List { generation: BuiltStamp },
}

impl Source {
    /// The source the list's state asks for: by `feed`, for the refresh `refreshes` or the list's `generation`.
    pub fn of(feed: Feed, generation: BuiltStamp, refreshes: u64) -> Self {
        match feed {
            Feed::Disk => Source::Disk { refreshes },
            Feed::List => Source::List { generation },
        }
    }
}

/// Where a drawn view gets the tree below the shown folder: read from disk (a local folder), or made from the
/// list's own items (search results, an archive, a server, a virtual place), which are all it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feed {
    Disk,
    List,
}
