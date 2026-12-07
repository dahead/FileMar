//! Progress of an operation, shared between the worker and the UI (lock-free counters).

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};

/// Where an operation is; kept in [`Progress`] as its `u8`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Phase {
    Scanning,
    Running,
    /// Waiting for a conflict decision.
    Conflict,
    Done,
    Cancelled,
}

impl TryFrom<u8> for Phase {
    type Error = u8;

    fn try_from(value: u8) -> Result<Phase, u8> {
        [Phase::Scanning, Phase::Running, Phase::Conflict, Phase::Done, Phase::Cancelled]
            .into_iter()
            .find(|phase| *phase as u8 == value)
            .ok_or(value)
    }
}

#[derive(Default)]
pub struct Progress {
    /// A [`Phase`] as its `u8`.
    phase: AtomicU8,
    total_bytes: AtomicU64,
    done_bytes: AtomicU64,
    total_items: AtomicU64,
    done_items: AtomicU64,
    /// The totals are still being counted while the operation runs (they only grow meanwhile).
    counting: AtomicBool,
    current: Mutex<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgressSnapshot {
    pub phase: Phase,
    pub total_bytes: u64,
    pub done_bytes: u64,
    pub total_items: u64,
    pub done_items: u64,
    /// The totals are still being counted: the percentage is not known yet.
    pub counting: bool,
    pub current: PathBuf,
}

impl ProgressSnapshot {
    /// No percentage to show yet: counting before the operation starts, or while it runs.
    pub fn indeterminate(&self) -> bool {
        self.phase == Phase::Scanning || self.counting
    }

    /// 0.0..=1.0, by bytes when there are any, otherwise by items.
    pub fn fraction(&self) -> f32 {
        let (done, total) = if self.total_bytes > 0 {
            (self.done_bytes, self.total_bytes)
        } else {
            (self.done_items, self.total_items)
        };
        if total == 0 { 0.0 } else { (done as f64 / total as f64).min(1.0) as f32 }
    }
}

impl Progress {
    pub fn snapshot(&self) -> ProgressSnapshot {
        ProgressSnapshot {
            phase: self.phase(),
            total_bytes: self.total_bytes.load(Ordering::Relaxed),
            done_bytes: self.done_bytes.load(Ordering::Relaxed),
            total_items: self.total_items.load(Ordering::Relaxed),
            done_items: self.done_items.load(Ordering::Relaxed),
            counting: self.counting.load(Ordering::Relaxed),
            current: self.current.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        }
    }

    pub fn phase(&self) -> Phase {
        // Only `set_phase` stores, so every value is a phase.
        Phase::try_from(self.phase.load(Ordering::Relaxed)).unwrap_or(Phase::Cancelled)
    }

    pub fn set_phase(&self, phase: Phase) {
        self.phase.store(phase as u8, Ordering::Relaxed);
    }

    pub fn set_totals(&self, bytes: u64, items: u64) {
        self.total_bytes.store(bytes, Ordering::Relaxed);
        self.total_items.store(items, Ordering::Relaxed);
    }

    /// Adds a counted source to the totals (counting while the operation runs).
    pub(crate) fn add_totals(&self, bytes: u64, items: u64) {
        self.total_bytes.fetch_add(bytes, Ordering::Relaxed);
        self.total_items.fetch_add(items, Ordering::Relaxed);
    }

    /// The work is over before its count: what was done is the total.
    pub(crate) fn totals_from_done(&self) {
        self.total_bytes.store(self.done_bytes.load(Ordering::Relaxed), Ordering::Relaxed);
        self.total_items.store(self.done_items.load(Ordering::Relaxed), Ordering::Relaxed);
    }

    pub fn set_counting(&self, counting: bool) {
        self.counting.store(counting, Ordering::Relaxed);
    }

    pub fn add_bytes(&self, n: u64) {
        self.done_bytes.fetch_add(n, Ordering::Relaxed);
    }

    pub fn add_items(&self, n: u64) {
        self.done_items.fetch_add(n, Ordering::Relaxed);
    }

    pub fn set_current(&self, path: &std::path::Path) {
        let mut current = self.current.lock().unwrap_or_else(|e| e.into_inner());
        current.clear();
        current.push(path);
    }
}
