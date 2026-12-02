//! Cancellation and pausing for background work. Cloned handles share one state; workers call
//! [`Control::checkpoint`] between steps (between files, per copied chunk, per folder).
//!
//! A cancellation is always [`Cancelled`]: returned as is, carried in an `io::Error` (`Cancelled.into()`, found
//! again with [`Cancelled::is`]), or a [`Completion::Stopped`] for work that ends with what it has. Never
//! `io::ErrorKind::Interrupted`: in `std` that means "try again" (EINTR), and `io::copy` retries it forever.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};

#[derive(Clone, Default)]
pub struct Control {
    inner: Arc<Inner>,
}

#[derive(Default)]
struct Inner {
    cancelled: AtomicBool,
    /// Only the root of a family of controls is paused; children wait with it.
    paused: Mutex<bool>,
    resumed: Condvar,
    /// A child is cancelled with its parent (or by itself).
    parent: Option<Control>,
    /// [`Control::never`]: cancelling it is a mistake and ignored.
    fixed: bool,
}

/// Work was cancelled. Shown as "Cancelled", never as an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(filemar_i18n::t("common.cancelled"))
    }
}

impl std::error::Error for Cancelled {}

impl From<Cancelled> for std::io::Error {
    /// `ErrorKind::Other` carrying [`Cancelled`] (not `Interrupted`, which means EINTR).
    fn from(c: Cancelled) -> Self {
        std::io::Error::other(c)
    }
}

impl Cancelled {
    /// Whether `e` is a cancellation: [`Cancelled`] itself, or carried in an `io::Error` or as the source of
    /// another error, at any depth.
    pub fn is(e: &(dyn std::error::Error + 'static)) -> bool {
        let mut next = Some(e);
        while let Some(e) = next {
            if e.is::<Cancelled>() {
                return true;
            }
            // `io::Error::source` skips the error it carries (it returns that error's source): look at it directly.
            next = match e.downcast_ref::<std::io::Error>().and_then(|io| io.get_ref()) {
                Some(carried) => Some(carried as &(dyn std::error::Error + 'static)),
                None => e.source(),
            };
        }
        false
    }
}

/// How work that can be stopped ended, when what it did is kept either way (totals counted so far).
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Completion {
    Done,
    /// Stopped early: the result is partial.
    Stopped,
}

impl Completion {
    pub(crate) fn is_done(self) -> bool {
        self == Completion::Done
    }
}

impl Control {
    pub fn new() -> Self {
        Self::default()
    }

    /// A control that is never cancelled, for callers that cannot cancel (shared, nothing allocated per call).
    pub fn never() -> &'static Control {
        // Made on first use; shared because it is never cancelled.
        static NEVER: OnceLock<Control> = OnceLock::new();
        NEVER.get_or_init(|| Control { inner: Arc::new(Inner { fixed: true, ..Inner::default() }) })
    }

    /// A control that is cancelled with this one, or by itself without cancelling this one (a part of the work
    /// that can end on its own). It pauses with this one; pausing the child itself pauses this one.
    pub fn child(&self) -> Control {
        Control { inner: Arc::new(Inner { parent: Some(self.clone()), ..Inner::default() }) }
    }

    /// The control whose pause state the family shares.
    fn root(&self) -> &Inner {
        let mut c = self;
        while let Some(parent) = &c.inner.parent {
            c = parent;
        }
        &c.inner
    }

    fn paused_state(&self) -> MutexGuard<'_, bool> {
        self.root().paused.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn cancel(&self) {
        if self.inner.fixed {
            debug_assert!(false, "Control::never() cancelled");
            return;
        }
        self.inner.cancelled.store(true, Ordering::Relaxed);
        let mut paused = self.paused_state();
        // Wake a paused worker so it can see the cancellation; a cancelled root is no longer paused.
        if self.inner.parent.is_none() {
            *paused = false;
        }
        drop(paused);
        self.root().resumed.notify_all();
    }

    pub fn is_cancelled(&self) -> bool {
        self.inner.cancelled.load(Ordering::Relaxed) || self.inner.parent.as_ref().is_some_and(Control::is_cancelled)
    }

    pub fn pause(&self) {
        *self.paused_state() = true;
    }

    pub fn resume(&self) {
        *self.paused_state() = false;
        self.root().resumed.notify_all();
    }

    pub fn is_paused(&self) -> bool {
        *self.paused_state()
    }

    /// Blocks while paused; returns `Err(Cancelled)` once cancelled.
    pub fn checkpoint(&self) -> Result<(), Cancelled> {
        if self.is_cancelled() {
            return Err(Cancelled);
        }
        let mut paused = self.paused_state();
        while *paused && !self.is_cancelled() {
            paused = self.root().resumed.wait(paused).unwrap_or_else(|e| e.into_inner());
        }
        if self.is_cancelled() { Err(Cancelled) } else { Ok(()) }
    }
}
