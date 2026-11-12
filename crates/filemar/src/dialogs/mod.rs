//! Modal dialogs of a window: properties, batch rename, disk usage, open with, tab sessions, group name and the
//! confirmation questions, select by pattern, connect to server. Each dialog is an entity the window shows over a dimmed backdrop
//! (`widgets::modal::overlay`, hosted by `app/dialog.rs`); it handles Esc (cancel), Enter (default button) and Tab
//! (focus moves between its fields, never out of the dialog) itself and reports its answer as an event.
//! Background work (sizes, hashes, scans) runs on worker threads that send messages to a foreground task
//! ([`pump`]); no dialog does I/O on the UI thread.

pub mod batch_rename;
pub mod confirm;
pub mod connect_server;
pub mod disk_usage;
pub mod open_with;
pub mod pattern_select;
pub mod plugin_dialog;
pub mod properties;
mod props_details;
mod props_view;
mod rename_view;
pub mod tab_sessions;
mod treemap;

pub use properties::Properties;

use futures::StreamExt as _;
use futures::channel::mpsc::UnboundedSender;
use gpui::{App, Context, FocusHandle, Task, Window};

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

/// Moves the focus to the next (or previous) of `order`, wrapping around: Tab stays inside the dialog.
pub fn cycle_focus(order: &[FocusHandle], back: bool, window: &mut Window, cx: &mut App) {
    if order.is_empty() {
        return;
    }
    let current = order.iter().position(|f| f.is_focused(window));
    let n = order.len();
    let next = match current {
        Some(i) if back => (i + n - 1) % n,
        Some(i) => (i + 1) % n,
        None if back => n - 1,
        None => 0,
    };
    window.focus(&order[next], cx);
}

/// Starts a named worker thread (dialogs never block the UI thread).
pub fn spawn_worker(name: &str, job: impl FnOnce() + Send + 'static) {
    if let Err(e) = std::thread::Builder::new().name(name.into()).spawn(job) {
        crate::notice::error(filemar_core::tf!("That did not work: {}", e));
        eprintln!("filemar: cannot start the {name} thread");
    }
}
