//! Messages for the user: a [`Notice`] says something with a [`Severity`]; it is worded once, where it is shown
//! ([`Notice::shown`]). From anywhere in the process – a worker thread or code without a window at hand – [`post`]
//! hands one to the most recently used window, which shows it in its status bar. A release build has no console,
//! so a failure that is only printed is never seen. Which window shows a message is the window layer's choice: it
//! hands [`start`] the function that shows one.

use futures::StreamExt as _;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui::{App, SharedString};
use std::error::Error;
use std::sync::OnceLock;
use std::time::Duration;

/// How a message is shown: plain, or in the error color.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Severity {
    Info,
    Error,
}

/// A message for the user: what it says and how it is shown.
pub struct Notice {
    severity: Severity,
    kind: NoticeKind,
}

/// What a notice says.
enum NoticeKind {
    /// A sentence its source worded with the values at hand (a count, a name).
    Text(String),
    /// A failure that words itself (its `Display`) when the notice is shown.
    Failure(Box<dyn Error + Send + Sync>),
}

impl Notice {
    pub fn new(severity: Severity, text: impl Into<String>) -> Self {
        Notice { severity, kind: NoticeKind::Text(text.into()) }
    }

    pub fn info(text: impl Into<String>) -> Self {
        Self::new(Severity::Info, text)
    }

    pub fn error(text: impl Into<String>) -> Self {
        Self::new(Severity::Error, text)
    }

    /// A failure, shown as an error in its own words.
    pub fn failure(failure: impl Error + Send + Sync + 'static) -> Self {
        Notice { severity: Severity::Error, kind: NoticeKind::Failure(Box::new(failure)) }
    }

    pub fn severity(&self) -> Severity {
        self.severity
    }

    /// The notice worded for showing.
    pub fn shown(&self) -> Shown {
        let text = match &self.kind {
            NoticeKind::Text(text) => text.clone(),
            NoticeKind::Failure(failure) => failure.to_string(),
        };
        Shown { severity: self.severity, text: text.into() }
    }
}

/// A notice as it is shown: worded once, kept while it is on screen.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Shown {
    pub severity: Severity,
    pub text: SharedString,
}

impl Shown {
    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }
}

// Set once by `start` (the app's start); process-wide so any thread can tell the user.
static SENDER: OnceLock<UnboundedSender<Notice>> = OnceLock::new();

/// How long a message waits for the first window (a message of the start).
const WINDOW_WAIT: Duration = Duration::from_millis(250);
const WINDOW_TRIES: u32 = 40;

/// Shows `notice` in the status bar of the window last used. From any thread. Its text also goes to the app's log
/// (`trace::log`).
pub fn post(notice: Notice) {
    crate::trace::log(&format!("filemar: {}", notice.shown().text));
    if let Some(tx) = SENDER.get() {
        let _ = tx.unbounded_send(notice);
    }
}

/// An error message, see [`post`].
pub fn error(text: String) {
    post(Notice::error(text));
}

/// A failure, in its own words, see [`post`].
pub fn failure(failure: impl Error + Send + Sync + 'static) {
    post(Notice::failure(failure));
}

/// Starts the foreground task that hands the messages to `show`, which shows one in the window used last and hands
/// it back when no window took it (none at the start: the message waits for the first one).
pub fn start(show: fn(Notice, &mut App) -> Option<Notice>, cx: &mut App) {
    let (tx, mut rx) = unbounded();
    if SENDER.set(tx).is_err() {
        return;
    }
    cx.spawn(async move |cx| {
        while let Some(notice) = rx.next().await {
            let mut waiting = Some(notice);
            for _ in 0..WINDOW_TRIES {
                let Some(notice) = waiting.take() else { break };
                waiting = cx.update(|cx| show(notice, cx));
                if waiting.is_none() {
                    break;
                }
                cx.background_executor().timer(WINDOW_WAIT).await;
            }
        }
    })
    .detach();
}
