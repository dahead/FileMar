//! Lanes: blocking work keyed by what it waits on (a drive). Per key at most one thread runs and at most one task
//! waits; a newer task replaces the waiting one or is folded into it ([`LaneTask::merge`]), and may cancel the
//! running one ([`LaneTask::control`]). When the running task ends, the waiting one starts on a new thread. A thread
//! that hangs (a network drive that does not answer) thus holds up only its key: no further threads pile up behind
//! it, and the number of threads stays bounded by the number of keys.

use filemar_fs::control::Control;
use std::collections::HashMap;
use std::hash::Hash;
use std::io;
use std::sync::{Arc, Mutex, MutexGuard};

/// A task of a lane.
pub trait LaneTask: Send + 'static {
    /// Does the work (on the lane's thread).
    fn run(self);

    /// Folds the newer task `next` into this waiting one; by default the newer one replaces it.
    fn merge(&mut self, next: Self)
    where
        Self: Sized,
    {
        *self = next;
    }

    /// What a newer task of the same key cancels while this one runs; by default nothing.
    fn control(&self) -> Option<Control> {
        None
    }
}

/// A plain closure: the newest replaces a waiting one, the running one runs to its end.
pub type LaneJob = Box<dyn FnOnce() + Send>;

impl LaneTask for LaneJob {
    fn run(self) {
        self()
    }
}

/// One key's lane: its thread runs (`running`, with what a newer task cancels), and the task waiting for it.
struct Lane<T> {
    running: Option<Control>,
    waiting: Option<T>,
}

struct Shared<K, T> {
    name: &'static str,
    lanes: Mutex<HashMap<K, Lane<T>>>,
}

/// The lanes of one kind of work, by key `K`; cheap to clone (the clones share the lanes).
pub struct Lanes<K, T> {
    shared: Arc<Shared<K, T>>,
}

impl<K, T> Clone for Lanes<K, T> {
    fn clone(&self) -> Self {
        Self { shared: self.shared.clone() }
    }
}

impl<K: Clone + Eq + Hash + Send + 'static, T: LaneTask> Lanes<K, T> {
    /// Lanes whose threads are named `name`.
    pub fn new(name: &'static str) -> Self {
        Self { shared: Arc::new(Shared { name, lanes: Mutex::default() }) }
    }

    /// Runs `task` in the lane of `key`: at once on a new thread when the lane is free, else after the running
    /// task (cancelling it if it says so), merged with a task that waits already. Err: the thread could not start
    /// (the task is dropped, the lane stays free).
    pub fn submit(&self, key: K, task: T) -> io::Result<()> {
        let mut lanes = self.lanes();
        if let Some(lane) = lanes.get_mut(&key) {
            if let Some(running) = &lane.running {
                running.cancel();
            }
            match &mut lane.waiting {
                Some(waiting) => waiting.merge(task),
                None => lane.waiting = Some(task),
            }
            return Ok(());
        }
        lanes.insert(key.clone(), Lane { running: task.control(), waiting: None });
        drop(lanes);
        self.spawn(key, task)
    }

    fn lanes(&self) -> MutexGuard<'_, HashMap<K, Lane<T>>> {
        self.shared.lanes.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Starts `task` on a new thread of the lane of `key` (which is marked running); a thread that cannot start
    /// frees the lane.
    fn spawn(&self, key: K, task: T) -> io::Result<()> {
        let lanes = self.clone();
        let next = key.clone();
        let started = super::start(self.shared.name, move || {
            // Also on a panic: the lane goes on with its waiting task, or is freed.
            let _end = End { lanes, key: next };
            task.run();
        });
        started.map(drop).inspect_err(|_| {
            self.lanes().remove(&key);
        })
    }

    /// The running task of `key` ended: the waiting one starts, else the lane is freed.
    fn ended(&self, key: K) {
        let mut lanes = self.lanes();
        let Some(lane) = lanes.get_mut(&key) else { return };
        let Some(task) = lane.waiting.take() else {
            lanes.remove(&key);
            return;
        };
        lane.running = task.control();
        drop(lanes);
        if let Err(e) = self.spawn(key, task) {
            crate::trace::log(&format!("filemar: cannot start the {} thread: {e}", self.shared.name));
        }
    }
}

/// Ends a lane's running task when its thread ends.
struct End<K: Clone + Eq + Hash + Send + 'static, T: LaneTask> {
    lanes: Lanes<K, T>,
    key: K,
}

impl<K: Clone + Eq + Hash + Send + 'static, T: LaneTask> Drop for End<K, T> {
    fn drop(&mut self) {
        self.lanes.ended(self.key.clone());
    }
}
