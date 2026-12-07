//! The automatic job queue at run time (its rules are fs's `transfer::plan_queue`): a job that queues starts only when
//! no earlier job uses one of its drives; until then it has no worker, only what starts it ([`Waiting`]). While it
//! waits its sources are counted on a worker, and a small job starts at once. The queue decides again whenever
//! something changes: a job starts or ends, is paused, held, resumed, cancelled, started now or moved
//! (`Operations::schedule`).

use super::JobSpec;
use super::poll::Wake;
use filemar_fs::control::Control;
use filemar_fs::transfer::JobId;
use filemar_fs::transfer::{self, OpContext, Totals};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

/// A waiting job's card appears after this long, unless it started meanwhile (a small one does at once).
pub(super) const SHOW_WAITING_AFTER: Duration = Duration::from_millis(400);

/// The count of a waiting job's sources, as far as it takes to know whether they are small.
enum CountState {
    NotStarted,
    /// On a worker: its stop switch and its result (`None`: not small).
    Running {
        stop: Control,
        result: Receiver<Option<Totals>>,
    },
    /// Small: it starts at once.
    Small,
    /// Not small, or the count failed.
    Large,
}

/// Whether a waiting job takes part in the queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hold {
    /// It waits for its turn, behind the job it waits for (`None`: none so far).
    Free { behind: Option<JobId> },
    /// Held by the user: it neither starts nor blocks other jobs.
    Held,
}

/// What a waiting task needs to start, and what it waits for.
pub(crate) struct Waiting {
    spec: JobSpec,
    ctx: OpContext,
    hold: Hold,
    count: CountState,
    since: Instant,
}

impl Waiting {
    pub(super) fn new(spec: JobSpec, ctx: OpContext) -> Self {
        Waiting { spec, ctx, hold: Hold::Free { behind: None }, count: CountState::NotStarted, since: Instant::now() }
    }

    /// What starts the job.
    pub(super) fn into_job(self) -> (JobSpec, OpContext) {
        self.stop_count();
        (self.spec, self.ctx)
    }

    pub(crate) fn held(&self) -> bool {
        self.hold == Hold::Held
    }

    /// Held by the user, or let go (it waits again, behind nothing until the queue decides).
    pub(super) fn toggle_held(&mut self) {
        self.hold = match self.hold {
            Hold::Held => Hold::Free { behind: None },
            Hold::Free { .. } => Hold::Held,
        };
    }

    /// The id of the job it waits for (`None`: it does not wait, or it is held).
    pub(crate) fn waits_for(&self) -> Option<JobId> {
        match self.hold {
            Hold::Free { behind } => behind,
            Hold::Held => None,
        }
    }

    /// Small enough to start at once, and not held.
    pub(super) fn starts_at_once(&self) -> bool {
        !self.held() && matches!(self.count, CountState::Small)
    }

    pub(super) fn is_counting(&self) -> bool {
        matches!(self.count, CountState::Running { .. })
    }

    /// Since when it waits.
    pub(super) fn since(&self) -> Instant {
        self.since
    }

    /// It waits for job `id`; its sources are counted meanwhile (once).
    pub(super) fn wait_behind(&mut self, id: JobId, wake: &Wake) {
        if let Hold::Free { behind } = &mut self.hold {
            *behind = Some(id);
        }
        self.start_count(wake);
    }

    /// Takes the count's result once it is there.
    pub(super) fn poll_count(&mut self) {
        let CountState::Running { result, .. } = &self.count else { return };
        self.count = match result.try_recv() {
            Ok(Some(_)) => CountState::Small,
            Ok(None) | Err(TryRecvError::Disconnected) => CountState::Large,
            Err(TryRecvError::Empty) => return,
        };
    }

    pub(super) fn stop_count(&self) {
        if let CountState::Running { stop, .. } = &self.count {
            stop.cancel();
        }
    }

    /// Counts its local sources on a worker (once), as far as it takes to know whether they are small.
    fn start_count(&mut self, wake: &Wake) {
        if !matches!(self.count, CountState::NotStarted) {
            return;
        }
        let Some(paths) = self.spec.counted_paths() else {
            self.count = CountState::Large;
            return;
        };
        let (control, (tx, rx)) = (Control::new(), channel());
        let (stop, wake) = (control.clone(), wake.clone());
        let spawned = filemar_ui_base::worker::start("filemar queue count", move || {
            let _ = tx.send(transfer::small_totals(&paths, &stop).ok().flatten());
            let _ = wake.unbounded_send(());
        });
        self.count = match spawned {
            Ok(_) => CountState::Running { stop: control, result: rx },
            Err(_) => CountState::Large,
        };
    }
}
