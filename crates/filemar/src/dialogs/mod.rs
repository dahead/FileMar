//! Modal dialogs of a window: properties, batch rename, disk usage, open with, tab sessions, group name and the
//! confirmation questions, select by pattern, connect to server, disconnect and saved searches. Each dialog is an
//! entity the window shows over a dimmed backdrop
//! (`widgets::modal::overlay`, hosted by `app/dialog.rs`); it handles Esc (cancel) and Enter (default button,
//! unless a push button has the focus: Enter clicks that one) itself and reports its answer as an event. Tab moves
//! through its text fields and controls and never leaves it (`widgets::focus`, set up by the overlay).
//! Background work (sizes, hashes, scans) runs on worker threads that send messages to a foreground task
//! ([`pump`]); no dialog does I/O on the UI thread.

pub mod batch_rename;
pub mod confirm;
pub mod connect_server;
pub mod disconnect;
pub mod disk_usage;
pub mod open_with;
pub mod pattern_select;
pub mod properties;
mod props_details;
mod props_view;
mod rename_view;
pub mod saved_search;
mod saved_search_view;
pub mod sync_pair;
pub mod tab_sessions;
pub mod tag_edit;
mod treemap;

pub use properties::Properties;

use futures::StreamExt as _;
use futures::channel::mpsc::UnboundedSender;
use gpui::{Context, Task};

/// The common answer of dialogs that only close (properties, open with).
#[derive(Clone, Debug)]
pub enum DialogEvent {
    Close,
}

/// A channel for worker threads and the foreground task that applies their messages to the dialog `V` (the task
/// ends with the dialog). Workers send with the returned sender; `apply` runs on the UI thread.
pub fn pump<V: 'static, M: Send + 'static>(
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

/// Starts a named worker thread (dialogs never block the UI thread).
pub fn spawn_worker(name: &str, job: impl FnOnce() + Send + 'static) {
    if let Err(e) = std::thread::Builder::new().name(name.into()).spawn(job) {
        crate::notice::error(filemar_core::tf!("common.did_not_work", e));
        eprintln!("filemar: cannot start the {name} thread");
    }
}
