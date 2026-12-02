//! The list's pump: the channel every worker of the list (listing, icons, sizes, search, watcher, opening files)
//! sends its result into. The foreground task that takes the results whenever a worker signals is the pane's
//! (`pane/make.rs`), which calls [`FileList::receive`]; the views' workers have their own channel, the pane's.

use super::receive::Async;
use std::sync::mpsc::{Receiver, Sender, channel};

pub(super) struct Pump {
    rx: Receiver<Async>,
}

impl Pump {
    /// The channel; gives the pump and the list's workers' sender.
    pub(super) fn new() -> (Self, Sender<Async>) {
        let (send, rx) = channel();
        (Self { rx }, send)
    }

    /// The next result a worker delivered, if any.
    pub(super) fn next(&self) -> Option<Async> {
        self.rx.try_recv().ok()
    }
}
