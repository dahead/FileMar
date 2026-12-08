//! What a compare view (`::Compare:12`) keeps of the result it shows: the job's result (kept alive while the view
//! shows it), the result as it stands now, and the checksums computed on demand for its files with their running
//! computation.

use crate::compared::{Checksum, SharedResult, Shown};
use filemar_fs::compare::{FileIx, Progress};
use filemar_fs::control::Control;
use filemar_fs::listing::ItemIx;
use filemar_fs::usage::HashAlgorithm;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

/// Numbers every checksum computation of the process, so a value of an earlier one is never taken for a newer one
/// (a counter in the part would start again when the part goes into the folder cache).
static RUNS: AtomicU64 = AtomicU64::new(0);

/// The shown result and its checksums.
#[derive(Default)]
pub(in crate::list) struct ComparedView {
    /// The job's result (kept alive while the view shows it) and the result as it stands now.
    result: Option<SharedResult>,
    shown: Option<Arc<Shown>>,
    /// Computed checksums by file index of the job's result, their algorithm, and the running computation.
    checksums: Vec<Option<Checksum>>,
    algorithm: Option<HashAlgorithm>,
    running: Option<Running>,
}

/// A checksum computation on its worker; it stops when this goes (the view left, the tab closed, a new run).
struct Running {
    run: RunId,
    control: Control,
    /// Done so far (counted by the worker, for the progress).
    done: Arc<AtomicUsize>,
    /// Values not arrived yet: at 0 the computation is over.
    left: usize,
    /// Values asked for.
    total: usize,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.control.cancel();
    }
}

/// The number of a checksum computation; values of another one are not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::list) struct RunId(u64);

/// A checksum computation to start on a worker.
pub(super) struct ChecksumRun {
    pub(super) run: RunId,
    pub(super) control: Control,
    /// Counts the values done, for the progress.
    pub(super) done: Arc<AtomicUsize>,
    /// The files, each with its file index in the job's result.
    pub(super) files: Vec<(FileIx, PathBuf)>,
}

impl ComparedView {
    /// The loader read the result; checksums computed for its files stay unless it is another result.
    pub(in crate::list) fn set(&mut self, result: SharedResult, shown: Arc<Shown>) {
        let same = self.result.as_ref().is_some_and(|r| Arc::ptr_eq(r, &result));
        if !same {
            self.stop();
            *self = ComparedView { result: Some(result), ..Default::default() };
        }
        self.shown = Some(shown);
    }

    /// The shown result with which item each of its files is.
    pub(in crate::list) fn shown(&self) -> Option<&Shown> {
        self.shown.as_deref()
    }

    /// The checksum of the file item `i` shows.
    pub(in crate::list) fn checksum_of(&self, i: ItemIx) -> Option<&Checksum> {
        let origin = self.shown.as_ref()?.origin_of(i)?;
        self.checksums.get(origin.as_usize())?.as_ref()
    }

    /// The algorithm of the computed checksums (none computed: `None`).
    pub(super) fn algorithm(&self) -> Option<HashAlgorithm> {
        self.algorithm
    }

    /// While checksums are computed: how many are done of how many.
    pub(super) fn progress(&self) -> Option<Progress> {
        let running = self.running.as_ref()?;
        Some(Progress { done: running.done.load(Ordering::Relaxed), total: running.total })
    }

    /// The computed checksums by file of the shown result (through its place in the job's result).
    pub(super) fn checksums_by_file(&self) -> Option<Vec<Option<Checksum>>> {
        let files = self.shown.as_ref()?.files();
        Some(files.map(|f| self.checksums.get(f.origin.as_usize()).cloned().flatten()).collect())
    }

    /// Starts a computation of every shown file's checksum with `algorithm` (an earlier one stops); `None` without
    /// a result.
    pub(super) fn start(&mut self, algorithm: HashAlgorithm) -> Option<ChecksumRun> {
        let (Some(shown), Some(all)) = (self.shown.clone(), self.result.as_ref().and_then(|r| r.get())) else {
            return None;
        };
        let all = all.files.len();
        // By file index of the job's result.
        let paths: Vec<(FileIx, PathBuf)> = shown.files().map(|f| (f.origin, f.file.path.clone())).collect();
        self.stop();
        self.checksums = vec![None; all];
        self.algorithm = Some(algorithm);
        let (control, done) = (Control::new(), Arc::new(AtomicUsize::new(0)));
        let run = RunId(RUNS.fetch_add(1, Ordering::Relaxed) + 1);
        let (left, total) = (paths.len(), paths.len());
        self.running = Some(Running { run, control: control.clone(), done: done.clone(), left, total });
        Some(ChecksumRun { run, control, done, files: paths })
    }

    /// A checksum of computation `run` arrived from the worker.
    pub(in crate::list) fn set_checksum(&mut self, run: RunId, i: FileIx, value: Checksum) {
        let Some(running) = self.running.as_mut().filter(|r| r.run == run) else { return };
        let Some(slot) = self.checksums.get_mut(i.as_usize()) else { return };
        if slot.replace(value).is_none() {
            running.left -= 1;
        }
        if running.left == 0 {
            self.running = None;
        }
    }

    /// Stops a running computation.
    pub(super) fn stop(&mut self) {
        self.running = None;
    }

    /// Leaving the shown folder: the result and its checksums go with it (into the folder cache, or away), so a
    /// list that shows something else keeps no result alive.
    pub(in crate::list) fn take(&mut self) -> ComparedView {
        self.stop();
        std::mem::take(self)
    }

    /// The job's result has files (also those the view no longer shows).
    pub(super) fn has_files(&self) -> bool {
        self.result.as_ref().and_then(|r| r.get()).is_some_and(|r| !r.files.is_empty())
    }
}
