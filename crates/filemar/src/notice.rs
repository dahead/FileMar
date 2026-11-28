//! Messages for the user from anywhere in the process: a worker thread or code without a window at hand posts a
//! text, and the most recently used window shows it in its status bar. A release build has no console, so a
//! failure that is only printed is never seen.
#![allow(clippy::print_stderr, reason = "migrated in M5")]

use crate::windows::Windows;
use futures::StreamExt as _;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui::App;
use std::sync::OnceLock;
use std::time::Duration;

static SENDER: OnceLock<UnboundedSender<(String, bool)>> = OnceLock::new();

/// How long a message waits for the first window (a message of the start).
const WINDOW_WAIT: Duration = Duration::from_millis(250);
const WINDOW_TRIES: u32 = 40;

/// Shows `text` in the status bar of the window last used (`error`: in the error color). From any thread. The
/// text also goes to the console, for debug builds and logs.
pub fn post(text: String, error: bool) {
    eprintln!("filemar: {text}");
    if let Some(tx) = SENDER.get() {
        let _ = tx.unbounded_send((text, error));
    }
}

/// An error message, see [`post`].
pub fn error(text: String) {
    post(text, true);
}

/// Starts the foreground task that hands the messages to a window.
pub fn start(cx: &mut App) {
    let (tx, mut rx) = unbounded();
    if SENDER.set(tx).is_err() {
        return;
    }
    cx.spawn(async move |cx| {
        while let Some((text, error)) = rx.next().await {
            for _ in 0..WINDOW_TRIES {
                let handle = cx.update(|cx| {
                    let windows = Windows::get(cx);
                    windows
                        .focus_order
                        .last()
                        .and_then(|id| windows.handle_of(id))
                        .or(windows.list.last().map(|w| w.handle))
                });
                if let Some(handle) = handle {
                    let text = text.clone();
                    if handle.update(cx, |root, _, cx| root.show_message(text, error, cx)).is_ok() {
                        break;
                    }
                }
                cx.background_executor().timer(WINDOW_WAIT).await;
            }
        }
    })
    .detach();
}
