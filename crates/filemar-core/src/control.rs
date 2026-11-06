//! Cancellation and pausing for background work. Cloned handles share one state; workers call
//! [`Control::checkpoint`] between steps (between files, per copied chunk, per folder).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};

#[derive(Clone, Default)]
pub struct Control {
    inner: Arc<Inner>,
}

#[derive(Default)]
struct Inner {
    cancelled: AtomicBool,
    paused: Mutex<bool>,
    resumed: Condvar,
}

/// Returned by [`Control::checkpoint`] when the work was cancelled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cancelled;

impl Control {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.inner.cancelled.store(true, Ordering::Relaxed);
        // Wake a paused worker so it can see the cancellation.
        *self.inner.paused.lock().unwrap_or_else(|e| e.into_inner()) = false;
        self.inner.resumed.notify_all();
    }

    pub fn is_cancelled(&self) -> bool {
        self.inner.cancelled.load(Ordering::Relaxed)
    }

    pub fn pause(&self) {
        *self.inner.paused.lock().unwrap_or_else(|e| e.into_inner()) = true;
    }

    pub fn resume(&self) {
        *self.inner.paused.lock().unwrap_or_else(|e| e.into_inner()) = false;
        self.inner.resumed.notify_all();
    }

    pub fn is_paused(&self) -> bool {
        *self.inner.paused.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Blocks while paused; returns `Err(Cancelled)` once cancelled.
    pub fn checkpoint(&self) -> Result<(), Cancelled> {
        if self.is_cancelled() {
            return Err(Cancelled);
        }
        let mut paused = self.inner.paused.lock().unwrap_or_else(|e| e.into_inner());
        while *paused {
            paused = self.inner.resumed.wait(paused).unwrap_or_else(|e| e.into_inner());
        }
        if self.is_cancelled() { Err(Cancelled) } else { Ok(()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn pause_resume_cancel() {
        let c = Control::new();
        assert_eq!(c.checkpoint(), Ok(()));
        c.pause();
        let worker = {
            let c = c.clone();
            std::thread::spawn(move || c.checkpoint())
        };
        std::thread::sleep(Duration::from_millis(30));
        assert!(!worker.is_finished(), "a paused checkpoint blocks");
        c.resume();
        assert_eq!(worker.join().unwrap(), Ok(()));
        c.pause();
        let worker = {
            let c = c.clone();
            std::thread::spawn(move || c.checkpoint())
        };
        c.cancel();
        assert_eq!(worker.join().unwrap(), Err(Cancelled));
    }
}
