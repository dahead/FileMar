//! The automatic job queue at run time (its rules are fs's `transfer::plan_queue`): a job that queues starts only when
//! no earlier job uses one of its drives; until then it has no worker, only what starts it ([`Waiting`]). While it
//! waits its sources are counted on a worker, and a small job starts at once. The queue decides again whenever
//! something changes: a job starts or ends, is paused, held, resumed, cancelled, started now or moved
//! (`Operations::schedule`).

use super::JobSpec;
use super::poll::Wake;
use filemar_fs::control::Control;
use filemar_fs::transfer::JobId;
use filemar_fs::transfer::{self, OpContext};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

/// A waiting job's card appears after this long, unless it started meanwhile (a small one does at once).
pub(super) const SHOW_WAITING_AFTER: Duration = Duration::from_millis(400);

/// The count of a waiting job's sources on a worker: its stop switch and its result (`None`: not small).
type Count = (Control, Receiver<Option<(u64, u64)>>);

/// What a waiting task needs to start, and what it waits for.
pub(crate) struct Waiting {
    spec: JobSpec,
    ctx: OpContext,
    /// Held by the user: it neither starts nor blocks other jobs.
    held: bool,
    /// The job it waits for.
    behind: Option<JobId>,
    /// Bytes and items of its sources, when they are small (counted while it waits): it starts at once.
    counted: Option<(u64, u64)>,
    /// The count running on a worker.
    count: Option<Count>,
    /// The count ended (small or not).
    count_done: bool,
    since: Instant,
}

impl Waiting {
    pub(super) fn new(spec: JobSpec, ctx: OpContext) -> Self {
        Waiting {
            spec,
            ctx,
            held: false,
            behind: None,
            counted: None,
            count: None,
            count_done: false,
            since: Instant::now(),
        }
    }

    /// What starts the job.
    pub(super) fn into_job(self) -> (JobSpec, OpContext) {
        self.stop_count();
        (self.spec, self.ctx)
    }

    pub(crate) fn held(&self) -> bool {
        self.held
    }

    pub(super) fn toggle_held(&mut self) {
        self.held = !self.held;
    }

    /// The id of the job it waits for (`None`: it does not wait, or it is held).
    pub(crate) fn waits_for(&self) -> Option<JobId> {
        self.behind.filter(|_| !self.held)
    }

    /// Small enough to start at once, and not held.
    pub(super) fn starts_at_once(&self) -> bool {
        !self.held && self.counted.is_some()
    }

    pub(super) fn is_counting(&self) -> bool {
        self.count.is_some()
    }

    /// Since when it waits.
    pub(super) fn since(&self) -> Instant {
        self.since
    }

    /// It waits for job `id`; its sources are counted meanwhile (once).
    pub(super) fn wait_behind(&mut self, id: JobId, wake: &Wake) {
        self.behind = Some(id);
        self.start_count(wake);
    }

    /// Takes the count's result once it is there.
    pub(super) fn poll_count(&mut self) {
        let Some((_, rx)) = &self.count else { return };
        match rx.try_recv() {
            Ok(counted) => {
                self.counted = counted;
                self.count = None;
                self.count_done = true;
            }
            Err(TryRecvError::Disconnected) => {
                self.count = None;
                self.count_done = true;
            }
            Err(TryRecvError::Empty) => {}
        }
    }

    pub(super) fn stop_count(&self) {
        if let Some((control, _)) = &self.count {
            control.cancel();
        }
    }

    /// Counts its local sources on a worker (once), as far as it takes to know whether they are small.
    fn start_count(&mut self, wake: &Wake) {
        if self.count.is_some() || self.count_done {
            return;
        }
        let Some(paths) = self.spec.counted_paths() else {
            self.count_done = true;
            return;
        };
        let (control, (tx, rx)) = (Control::new(), channel());
        let (stop, wake) = (control.clone(), wake.clone());
        let spawned = filemar_ui_base::worker::start("filemar queue count", move || {
            let _ = tx.send(transfer::small_totals(&paths, &stop).ok().flatten());
            let _ = wake.unbounded_send(());
        });
        match spawned {
            Ok(_) => self.count = Some((control, rx)),
            Err(_) => self.count_done = true,
        }
    }
}
