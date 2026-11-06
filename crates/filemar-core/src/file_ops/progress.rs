//! Progress of an operation, shared between the worker and the UI (lock-free counters).

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Scanning,
    Running,
    /// Waiting for a conflict decision.
    Conflict,
    Done,
    Cancelled,
}

#[derive(Default)]
pub struct Progress {
    phase: AtomicU8,
    total_bytes: AtomicU64,
    done_bytes: AtomicU64,
    total_items: AtomicU64,
    done_items: AtomicU64,
    current: Mutex<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgressSnapshot {
    pub phase: Phase,
    pub total_bytes: u64,
    pub done_bytes: u64,
    pub total_items: u64,
    pub done_items: u64,
    pub current: PathBuf,
}

impl ProgressSnapshot {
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
            current: self.current.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        }
    }

    pub fn phase(&self) -> Phase {
        match self.phase.load(Ordering::Relaxed) {
            0 => Phase::Scanning,
            1 => Phase::Running,
            2 => Phase::Conflict,
            3 => Phase::Done,
            _ => Phase::Cancelled,
        }
    }

    pub(crate) fn set_phase(&self, phase: Phase) {
        let value = match phase {
            Phase::Scanning => 0,
            Phase::Running => 1,
            Phase::Conflict => 2,
            Phase::Done => 3,
            Phase::Cancelled => 4,
        };
        self.phase.store(value, Ordering::Relaxed);
    }

    pub(crate) fn set_totals(&self, bytes: u64, items: u64) {
        self.total_bytes.store(bytes, Ordering::Relaxed);
        self.total_items.store(items, Ordering::Relaxed);
    }

    pub(crate) fn add_bytes(&self, n: u64) {
        self.done_bytes.fetch_add(n, Ordering::Relaxed);
    }

    pub(crate) fn add_items(&self, n: u64) {
        self.done_items.fetch_add(n, Ordering::Relaxed);
    }

    pub(crate) fn set_current(&self, path: &std::path::Path) {
        let mut current = self.current.lock().unwrap_or_else(|e| e.into_inner());
        current.clear();
        current.push(path);
    }
}
