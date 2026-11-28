//! Failures: the error for what this system cannot do, and those the platform layer notices after a call has
//! returned (a program it started ends with an error, a system callback fails): the application registers where
//! they go, so the user gets to see them – a release build has no console.

use std::io;
use std::sync::OnceLock;

type Handler = Box<dyn Fn(String) + Send + Sync>;

static HANDLER: OnceLock<Handler> = OnceLock::new();

/// Registers where failures go (once, at the start of the application). Called from any thread.
pub fn on_failure(handler: impl Fn(String) + Send + Sync + 'static) {
    let _ = HANDLER.set(Box::new(handler));
}

/// Tells the user about a failure (a full sentence in the UI language).
pub(crate) fn report(text: String) {
    match HANDLER.get() {
        Some(handler) => handler(text),
        None => eprintln!("filemar: {text}"),
    }
}

/// `Unsupported` with the text the user reads.
pub fn unsupported() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, filemar_i18n::t("common.not_supported_system"))
}
