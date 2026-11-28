//! The automatic job queue at run time (its rules are fs's `transfer::plan_queue`): a job that queues starts only when
//! no earlier job uses one of its drives; until then it has no worker, only what starts it. While it waits its sources
//! are counted on a worker, and a small job starts at once. The queue decides again whenever something changes: a job
//! starts or ends, is paused, held, resumed, cancelled, started now or moved.

use super::{JobSpec, Operations, Task};
use filemar_fs::control::Control;
use filemar_fs::transfer::OpContext;
use filemar_fs::transfer::{self, QueueEntry, Verdict};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

/// A waiting job's card appears after this long, unless it started meanwhile (a small one does at once).
const SHOW_WAITING_AFTER: Duration = Duration::from_millis(400);

/// The count of a waiting job's sources on a worker: its stop switch and its result (`None`: not small).
type Count = (Control, Receiver<Option<(u64, u64)>>);

/// What a waiting task needs to start, and what it waits for.
pub(super) struct Waiting {
    spec: JobSpec,
    ctx: OpContext,
    /// Held by the user: it neither starts nor blocks other jobs.
    pub(crate) held: bool,
    /// The job it waits for.
    pub(crate) behind: Option<u64>,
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
    fn start_count(&mut self, wake: &super::Wake) {
        if self.count.is_some() || self.count_done {
            return;
        }
        let Some(paths) = self.spec.counted_paths() else {
            self.count_done = true;
            return;
        };
        let (control, (tx, rx)) = (Control::new(), channel());
        let (stop, wake) = (control.clone(), wake.clone());
        let spawned = std::thread::Builder::new().name("filemar queue count".into()).spawn(move || {
            let _ = tx.send(transfer::small_totals(&paths, &stop).ok().flatten());
            let _ = wake.unbounded_send(());
        });
        match spawned {
            Ok(_) => self.count = Some((control, rx)),
            Err(_) => self.count_done = true,
        }
    }
}

impl Operations {
    /// Starts every waiting job whose turn it is (or that is small), and notes what the others wait for.
    pub(super) fn schedule(&mut self) {
        let small: Vec<bool> =
            self.tasks.iter().map(|t| t.waiting.as_ref().is_some_and(|w| !w.held && w.counted.is_some())).collect();
        let verdicts = {
            let states: Vec<_> = self.tasks.iter().map(Task::queue_state).collect();
            let entries: Vec<QueueEntry> =
                self.tasks.iter().zip(&states).map(|(t, &state)| QueueEntry { state, drives: &t.drives }).collect();
            transfer::plan_queue(&entries)
        };
        let ids: Vec<u64> = self.tasks.iter().map(|t| t.id).collect();
        for (i, verdict) in verdicts.into_iter().enumerate() {
            match verdict {
                Some(Verdict::Start) => self.launch(i),
                Some(Verdict::Behind(_)) if small[i] => self.launch(i),
                Some(Verdict::Behind(j)) => {
                    let wake = self.wake.clone();
                    if let Some(w) = &mut self.tasks[i].waiting {
                        w.behind = Some(ids[j]);
                        w.start_count(&wake);
                    }
                }
                None => {}
            }
        }
    }

    /// Starts the job of task `index` now.
    pub(super) fn launch(&mut self, index: usize) {
        let Some(waiting) = self.tasks[index].waiting.take() else { return };
        waiting.stop_count();
        match self.spawn(waiting.spec, waiting.ctx) {
            Ok(job) => self.tasks[index].launch(job),
            Err(e) => self.tasks[index].fail(filemar_i18n::tf!("ops.cannot_start_operation", e)),
        }
    }

    /// Whether a waiting task needs the poll task: it was cancelled, its count runs, or its card is still to come.
    pub(super) fn waiting_needs_poll(task: &Task) -> bool {
        task.waiting.as_ref().is_some_and(|w| task.control.is_cancelled() || w.count.is_some() || !task.auto_shown)
    }

    /// A waiting task that has waited long enough wants its card (the user sees that it waits).
    pub(super) fn show_waiting(task: &mut Task, now: Instant) {
        let Some(w) = &task.waiting else { return };
        if !task.auto_shown && now.duration_since(w.since) >= SHOW_WAITING_AFTER {
            task.auto_shown = true;
            if task.card.is_none() {
                task.wants_card.get_or_insert(now);
            }
        }
    }

    /// Pause / Resume of task `id` (a waiting one is held or let go).
    pub(crate) fn toggle_pause(&mut self, id: u64) {
        if let Some(task) = self.task_mut(id) {
            task.toggle_pause();
        }
        self.schedule();
        let _ = self.wake.unbounded_send(());
    }

    /// Cancel of task `id`.
    pub(crate) fn cancel(&mut self, id: u64) {
        if let Some(task) = self.task_mut(id) {
            task.cancel();
        }
        let _ = self.wake.unbounded_send(());
    }

    /// "Start now": the waiting task `id` starts without waiting for its drives.
    pub(crate) fn start_now(&mut self, id: u64) {
        if let Some(index) = self.tasks.iter().position(|t| t.id == id) {
            self.launch(index);
            self.schedule();
            let _ = self.wake.unbounded_send(());
        }
    }

    /// Moves the waiting task `id` before the waiting task in front of it (`up`) or after the one behind it.
    pub(crate) fn move_waiting(&mut self, id: u64, up: bool) {
        let Some(at) = self.tasks.iter().position(|t| t.id == id && t.is_waiting()) else { return };
        let other = if up {
            self.tasks[..at].iter().rposition(Task::is_waiting)
        } else {
            self.tasks[at + 1..].iter().position(Task::is_waiting).map(|i| at + 1 + i)
        };
        if let Some(other) = other {
            self.tasks.swap(at, other);
            self.schedule();
        }
    }

    /// Whether the waiting task `id` can move up (`up`) or down.
    pub(crate) fn can_move_waiting(&self, id: u64, up: bool) -> bool {
        let Some(at) = self.tasks.iter().position(|t| t.id == id && t.is_waiting()) else { return false };
        if up {
            self.tasks[..at].iter().any(Task::is_waiting)
        } else {
            self.tasks[at + 1..].iter().any(Task::is_waiting)
        }
    }

    /// Jobs still waiting for their turn (held ones included).
    pub(crate) fn waiting_count(&self) -> usize {
        self.tasks.iter().filter(|t| t.is_waiting() && !t.is_finished()).count()
    }
}
