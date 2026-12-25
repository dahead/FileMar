//! Why the list could not show its place ([`ReadError`]): kept by the list as the value its read or its saved search
//! answered with, and worded where the list shows it (in place of its items, or in the status bar).

use filemar_fs::server::ConnectProblem;
use filemar_fs::transfer::IoFailure;
use filemar_i18n::{t, tf};
use filemar_platform::AccessGrant;
use std::fmt;
use std::io::{self, ErrorKind};

/// Why the list's place could not be read or searched.
#[derive(Debug)]
pub(crate) enum ReadError {
    /// The folder is not there (any more).
    NotFound,
    /// The user may not open the folder: the system's refusal.
    Denied(IoFailure),
    /// The folder's server needs the user first (a password, a host key to accept).
    NeedsLogin(ConnectProblem),
    /// The folder could not be read: the system's reason.
    Folder(IoFailure),
    /// The archive whose folder is shown could not be read.
    Archive(io::Error),
    Trash(io::Error),
    /// The comparison whose result is shown is gone.
    CompareGone,
    /// The saved search shown is gone (deleted here or in another window).
    SavedSearchGone,
    /// The saved search has no folder of its own and was opened where no folder is shown.
    SavedSearchNoFolder,
    /// Searching reads every folder and file below: not over a server connection.
    SearchOnServer,
    /// The read could not start.
    NotStarted(io::Error),
    /// The read ended without its answer.
    Stopped,
}

impl ReadError {
    /// A folder that could not be read for the system's reason `e`.
    pub(crate) fn of_folder(e: IoFailure) -> ReadError {
        match e.kind() {
            ErrorKind::NotFound => ReadError::NotFound,
            ErrorKind::PermissionDenied => ReadError::Denied(e),
            _ => ReadError::Folder(e),
        }
    }

    /// What the user can allow in the system's settings so that the place can be read.
    pub(crate) fn missing_grant(&self) -> Option<AccessGrant> {
        let refusal = match self {
            ReadError::Denied(e) => e.error(),
            ReadError::Trash(e) => e,
            ReadError::NotFound
            | ReadError::NeedsLogin(_)
            | ReadError::Folder(_)
            | ReadError::Archive(_)
            | ReadError::CompareGone
            | ReadError::SavedSearchGone
            | ReadError::SavedSearchNoFolder
            | ReadError::SearchOnServer
            | ReadError::NotStarted(_)
            | ReadError::Stopped => return None,
        };
        filemar_platform::current().system().missing_grant(refusal)
    }
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            ReadError::NotFound => t("list.folder_does_not_exist").to_owned(),
            ReadError::Denied(_) => t("list.do_not_have_permission").to_owned(),
            ReadError::NeedsLogin(problem) => return problem.fmt(f),
            ReadError::Folder(e) => tf!("list.folder_cannot_read", e),
            ReadError::Archive(e) => tf!("list.archive_cannot_read", e),
            ReadError::Trash(e) => tf!("list.trash_cannot_read", e),
            ReadError::CompareGone => t("compare.result_gone").to_owned(),
            ReadError::SavedSearchGone => t("saved_search.gone").to_owned(),
            ReadError::SavedSearchNoFolder => t("saved_search.no_shown_folder").to_owned(),
            ReadError::SearchOnServer => t("list.search_not_on_server").to_owned(),
            ReadError::NotStarted(e) => tf!("list.cannot_start_reading_folder", e),
            ReadError::Stopped => t("list.reading_folder_stopped_unexpectedly").to_owned(),
        };
        f.write_str(&text)
    }
}

impl std::error::Error for ReadError {}

/// The error for a view, which tells the kinds apart and words them itself.
impl From<ReadError> for io::Error {
    fn from(e: ReadError) -> io::Error {
        let kind = match &e {
            ReadError::NotFound | ReadError::CompareGone | ReadError::SavedSearchGone => ErrorKind::NotFound,
            ReadError::Denied(_) | ReadError::NeedsLogin(_) => ErrorKind::PermissionDenied,
            ReadError::Folder(e) => e.kind(),
            ReadError::Archive(e) | ReadError::Trash(e) | ReadError::NotStarted(e) => e.kind(),
            ReadError::SavedSearchNoFolder | ReadError::SearchOnServer | ReadError::Stopped => ErrorKind::Other,
        };
        io::Error::new(kind, e)
    }
}
