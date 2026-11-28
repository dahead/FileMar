//! Messages for the user from anywhere in the process: a worker thread or code without a window at hand posts a
//! text, and the most recently used window shows it in its status bar. A release build has no console, so a
//! failure that is only printed is never seen. Which window shows a message is the window layer's choice: it
//! hands [`start`] the function that shows one.
#![allow(clippy::print_stderr, reason = "migrated in M5")]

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
pub(crate) fn post(text: String, error: bool) {
    eprintln!("filemar: {text}");
    if let Some(tx) = SENDER.get() {
        let _ = tx.unbounded_send((text, error));
    }
}

/// An error message, see [`post`].
pub(crate) fn error(text: String) {
    post(text, true);
}

/// Starts the foreground task that hands the messages to `show`, which shows one in the window used last and says
/// whether a window took it (none at the start: the message waits for the first one).
pub(crate) fn start(show: fn(String, bool, &mut App) -> bool, cx: &mut App) {
    let (tx, mut rx) = unbounded();
    if SENDER.set(tx).is_err() {
        return;
    }
    cx.spawn(async move |cx| {
        while let Some((text, error)) = rx.next().await {
            for _ in 0..WINDOW_TRIES {
                if cx.update(|cx| show(text.clone(), error, cx)) {
                    break;
                }
                cx.background_executor().timer(WINDOW_WAIT).await;
            }
        }
    })
    .detach();
}
