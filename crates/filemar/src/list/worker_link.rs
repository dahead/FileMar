//! The channel through which the list's workers (listing, icons, sizes, search, opening files) hand their results to
//! the list, and the wake-up of the task that takes them. The views' own workers have their own channel
//! (`view_link.rs`).

use super::loader::Wake;
use super::receive::Async;
use std::sync::Arc;
use std::sync::mpsc::Sender;

pub(in crate::list) struct WorkerLink {
    async_tx: Sender<Async>,
    /// Called by worker threads; wakes the foreground task that takes their results.
    wake: Wake,
}

impl WorkerLink {
    pub(in crate::list) fn new(async_tx: Sender<Async>, wake: Wake) -> Self {
        Self { async_tx, wake }
    }

    /// The channel's sending end, for a worker that sends many results and wakes the list itself.
    pub(in crate::list) fn tx(&self) -> Sender<Async> {
        self.async_tx.clone()
    }

    /// The wake-up of the task that takes the results.
    pub(in crate::list) fn wake(&self) -> Wake {
        self.wake.clone()
    }

    /// Sends a result to the list from a worker thread.
    pub(in crate::list) fn sender(&self) -> impl Fn(Async) + Send + 'static {
        let (tx, wake) = (self.async_tx.clone(), self.wake.clone());
        move |result| {
            if tx.send(result).is_ok() {
                wake();
            }
        }
    }

    /// Tells the window (through the list) about saved changes of opened server files.
    pub(in crate::list) fn remote_edit_notify(&self) -> crate::remote_files::Notify {
        let (tx, wake) = (std::sync::Mutex::new(self.async_tx.clone()), self.wake.clone());
        Arc::new(move |local, remote| {
            let sent = tx.lock().unwrap_or_else(|e| e.into_inner()).send(Async::RemoteEdited(local, remote)).is_ok();
            if sent {
                wake();
            }
            sent
        })
    }
}
