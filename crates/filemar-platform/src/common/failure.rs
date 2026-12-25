//! Failures: the error for what this system cannot do, and those the platform layer notices after a call has
//! returned ([`PlatformFailure`]: a program it started ends with an error, a system callback fails): the
//! application registers where they go, so the user gets to see them – a release build has no console. Diagnostics
//! no user can act on go to the application's log ([`diagnostic`], through the [`DiagnosticSink`] it installs).

use super::error::PlatformError;
use filemar_i18n::{t, tf};
use std::ffi::OsString;
use std::fmt;
use std::io;
use std::path::PathBuf;
use std::sync::OnceLock;

type Handler = Box<dyn Fn(PlatformFailure) + Send + Sync>;

/// A failure noticed after the call that caused it had returned.
#[derive(Debug)]
pub enum PlatformFailure {
    /// Opening `what` (a path or a web address) with its default application failed.
    OpenFailed { what: OsString, why: OpenFailure },
    /// `program` was not started with administrator rights.
    NotElevated { program: PathBuf, why: ElevationFailure },
    /// The system menu of items could not be shown.
    SystemMenuFailed(io::Error),
    /// Dragging files to another program failed.
    DragFailed(io::Error),
    /// Files another program offered (pasted or dropped, not on any disk yet) were not all written.
    VirtualFilesNotWritten { how: Offered, unwritten: Unwritten },
}

/// Why the system's opener could not open an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenFailure {
    NoSuchFile,
    /// No application opens items of this type.
    NoApplication,
    /// The opener ended with this exit code.
    Exit(i32),
}

/// Why a program did not get administrator rights.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ElevationFailure {
    /// The user may not have them, or nothing on this desktop could ask for the password.
    NotAuthorized,
    /// The system's own words.
    Told(String),
}

impl fmt::Display for ElevationFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ElevationFailure::NotAuthorized => t("platform.not_authorized"),
            ElevationFailure::Told(said) => said,
        })
    }
}

/// How another program offered files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offered {
    Pasted,
    Dropped,
}

/// The offered files that were not written.
#[derive(Debug)]
pub enum Unwritten {
    /// These files, each with why.
    Files(Vec<(PathBuf, io::Error)>),
    /// None of them: why.
    All(io::Error),
}

impl fmt::Display for Unwritten {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unwritten::Files(files) => {
                let list: Vec<String> = files.iter().map(|(path, e)| format!("{} ({e})", path.display())).collect();
                f.write_str(&list.join(", "))
            }
            Unwritten::All(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for Unwritten {}

impl fmt::Display for PlatformFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            PlatformFailure::OpenFailed { what, why } => {
                let why = match why {
                    OpenFailure::NoSuchFile => t("platform.file_does_not_exist").to_owned(),
                    OpenFailure::NoApplication => t("platform.no_application_opens_type").to_owned(),
                    OpenFailure::Exit(code) => tf!("platform.systems_opener_ended_error", code),
                };
                tf!("common.cannot_open", what.display(), why)
            }
            PlatformFailure::NotElevated { program, why } => tf!("platform.not_elevated", program.display(), why),
            PlatformFailure::SystemMenuFailed(e) => tf!("platform.system_menu_cannot_shown", e),
            PlatformFailure::DragFailed(e) => tf!("common.files_cannot_dragged_other", e),
            PlatformFailure::VirtualFilesNotWritten { how: Offered::Pasted, unwritten } => {
                tf!("platform.pasted_files_cannot_written", unwritten)
            }
            PlatformFailure::VirtualFilesNotWritten { how: Offered::Dropped, unwritten } => {
                tf!("platform.dropped_files_cannot_written", unwritten)
            }
        };
        f.write_str(&text)
    }
}

impl std::error::Error for PlatformFailure {}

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
pub fn on_failure(handler: impl Fn(PlatformFailure) + Send + Sync + 'static) {
    let _ = FAILURE_AND_LOG.failure.set(Box::new(handler));
}

/// Registers where diagnostics go (once, at the start of the application); until then they go to the console.
pub fn log_to(sink: impl DiagnosticSink + 'static) {
    let _ = FAILURE_AND_LOG.log.set(Box::new(sink));
}

/// Tells the user about a failure.
pub(crate) fn report(failure: PlatformFailure) {
    match FAILURE_AND_LOG.failure.get() {
        Some(handler) => handler(failure),
        None => diagnostic(format_args!("filemar: {failure}")),
    }
}

/// The error for what this system cannot do.
pub fn unsupported() -> io::Error {
    PlatformError::NotSupported.into()
}

/// Writes a diagnostic: what the platform layer could not set up and the user cannot act on, such as a watcher that
/// did not start. It goes to the application's log once one is installed, before that to the console (a debug
/// build's; a release build on Windows has none).
pub(crate) fn diagnostic(text: fmt::Arguments<'_>) {
    match FAILURE_AND_LOG.log.get() {
        Some(sink) => sink.write(&text.to_string()),
        None => eprintln!("{text}"),
    }
}
