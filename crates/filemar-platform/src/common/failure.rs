//! Failures: the error for what this system cannot do, and those the platform layer notices after a call has
//! returned (a program it started ends with an error, a system callback fails): the application registers where
//! they go, so the user gets to see them – a release build has no console. Diagnostics no user can act on go to
//! the application's log ([`diagnostic`], through the [`DiagnosticSink`] it installs).

use std::fmt;
use std::io;
use std::sync::OnceLock;

type Handler = Box<dyn Fn(String) + Send + Sync>;

/// Where the platform's diagnostics go: the application's log, installed once at its start ([`log_to`]).
pub trait DiagnosticSink: Send + Sync {
    /// Writes one diagnostic line.
    fn write(&self, text: &str);
}

/// The platform's two outlets, both registered by the application at its start.
struct Outlets {
    /// Where failures go, which the user must see ([`on_failure`]).
    failure: OnceLock<Handler>,
    /// Where diagnostics go, the application's log ([`log_to`]).
    log: OnceLock<Box<dyn DiagnosticSink>>,
}

/// The failure handler and the log sink: registered once by the application, used by the worker and service
/// threads that notice a failure or write a diagnostic. Until one is registered, both go to the console.
static FAILURE_AND_LOG: Outlets = Outlets { failure: OnceLock::new(), log: OnceLock::new() };

/// Registers where failures go (once, at the start of the application). Called from any thread.
pub fn on_failure(handler: impl Fn(String) + Send + Sync + 'static) {
    let _ = FAILURE_AND_LOG.failure.set(Box::new(handler));
}

/// Registers where diagnostics go (once, at the start of the application); until then they go to the console.
pub fn log_to(sink: impl DiagnosticSink + 'static) {
    let _ = FAILURE_AND_LOG.log.set(Box::new(sink));
}

/// Tells the user about a failure (a full sentence in the UI language).
pub(crate) fn report(text: String) {
    match FAILURE_AND_LOG.failure.get() {
        Some(handler) => handler(text),
        None => diagnostic(format_args!("filemar: {text}")),
    }
}

/// `Unsupported` with the text the user reads.
pub fn unsupported() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, filemar_i18n::t("common.not_supported_system"))
}

/// Writes a diagnostic: what the platform layer could not set up and the user cannot act on, such as a watcher that
/// did not start. It goes to the application's log once one is installed, before that to the console (a debug
/// build's; a release build on Windows has none).
#[expect(
    clippy::print_stderr,
    reason = "the platform crate's one console write, for diagnostics before the application installs its log"
)]
pub(crate) fn diagnostic(text: fmt::Arguments<'_>) {
    match FAILURE_AND_LOG.log.get() {
        Some(sink) => sink.write(&text.to_string()),
        None => eprintln!("{text}"),
    }
}
