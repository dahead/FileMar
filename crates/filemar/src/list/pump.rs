//! The list's pump: the channel every worker of the list sends its result into, and the one foreground task that
//! wakes the list to take them ([`FileList::receive`]) whenever a worker signals; wake-ups that piled up merge.

use super::FileList;
use super::loader::Wake;
use super::receive::Async;
use futures::StreamExt as _;
use gpui::{Context, Task};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

pub(super) struct Pump {
    rx: Receiver<Async>,
    /// Ends with the list.
    _task: Task<()>,
}

impl Pump {
    /// Starts the foreground task; gives the pump, the workers' sender and the wake function they call after sending.
    pub(super) fn start(cx: &mut Context<FileList>) -> (Self, Sender<Async>, Wake) {
        let (tx, mut wakes) = futures::channel::mpsc::unbounded::<()>();
        let wake: Wake = Arc::new(move || {
            let _ = tx.unbounded_send(());
        });
        let task = cx.spawn(async move |this, cx| {
            while wakes.next().await.is_some() {
                while wakes.try_recv().is_ok() {}
                if this.update(cx, |list, cx| list.receive(cx)).is_err() {
                    break;
                }
            }
        });
        let (send, rx) = channel();
        (Self { rx, _task: task }, send, wake)
    }

    /// The next result a worker delivered, if any.
    pub(super) fn next(&self) -> Option<Async> {
        self.rx.try_recv().ok()
    }
}
