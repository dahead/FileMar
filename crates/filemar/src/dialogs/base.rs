//! What every dialog shares: the answer of dialogs that only close, and the channel through which their workers'
//! messages reach the dialog on the UI thread.

use futures::StreamExt as _;
use futures::channel::mpsc::UnboundedSender;
use gpui::{Context, Task};

/// The common answer of dialogs that only close (properties, open with).
#[derive(Clone, Debug)]
pub(crate) enum DialogEvent {
    Close,
}

/// A channel for worker threads and the foreground task that applies their messages to the dialog `V` (the task
/// ends with the dialog). Workers send with the returned sender; `apply` runs on the UI thread.
pub(crate) fn pump<V: 'static, M: Send + 'static>(
    cx: &mut Context<V>,
    apply: fn(&mut V, M, &mut Context<V>),
) -> (UnboundedSender<M>, Task<()>) {
    let (tx, mut rx) = futures::channel::mpsc::unbounded::<M>();
    let task = cx.spawn(async move |this, cx| {
        while let Some(msg) = rx.next().await {
            if this.update(cx, |v, cx| apply(v, msg, cx)).is_err() {
                break;
            }
        }
    });
    (tx, task)
}
