//! Modal dialogs of a window: properties, batch rename, disk usage, open with, tab sessions, group name and the
//! confirmation questions, select by pattern, connect to server, disconnect and saved searches. Each dialog is an
//! entity the window shows over a dimmed backdrop
//! (`widgets::modal::overlay`, hosted by `app/dialog.rs`); it handles Esc (cancel) and Enter (default button,
//! unless a push button has the focus: Enter clicks that one) itself and reports its answer as an event. Tab moves
//! through its text fields and controls and never leaves it (`widgets::focus`, set up by the overlay).
//! Background work (sizes, hashes, scans) runs on worker threads that send messages to a foreground task
//! ([`pump`]); no dialog does I/O on the UI thread.
#![allow(clippy::multiple_inherent_impl, clippy::partial_pub_fields, reason = "migrated in M6")]

pub(crate) mod batch_rename;
pub(crate) mod confirm;
pub(crate) mod connect_server;
pub(crate) mod disconnect;
pub(crate) mod disk_usage;
pub(crate) mod open_with;
pub(crate) mod pattern_select;
pub(crate) mod properties;
mod props_details;
mod props_view;
mod rename_view;
pub(crate) mod saved_search;
mod saved_search_view;
pub(crate) mod sync_pair;
pub(crate) mod tab_sessions;
pub(crate) mod tag_edit;
mod treemap;

pub(crate) use properties::Properties;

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
