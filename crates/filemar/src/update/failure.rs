//! Why an update failed ([`UpdateFailure`]): its check or download ([`UpdateError`]), or putting it in place and
//! starting it ([`InstallError`], with [`StartFailure`] for a new program that did not run). Kept in the phase and
//! worded on the settings' updates page.

use filemar_core::update::UpdateError;
use filemar_i18n::{t, tf};
use std::fmt;
use std::io;
use std::process::ExitStatus;

/// Why the last check, download or installation failed.
#[derive(Debug)]
pub(crate) enum UpdateFailure {
    Update(UpdateError),
    Install(InstallError),
}

/// Why the downloaded update could not be installed; the old program stays.
#[derive(Debug)]
pub(crate) enum InstallError {
    /// The open windows and tabs could not be saved for the new program.
    SaveTabs(io::Error),
    /// The new program could not be put in place of the old one.
    Replace(io::Error),
    /// The installation's worker ended without its answer.
    Stopped,
    /// The new program could not be started.
    Start(io::Error),
    /// The new program was started but did not confirm that it runs.
    DidNotStart(StartFailure),
    /// The installation failed (`failure`) after the new program was in place, and the old program could not be
    /// put back (`error`): it is still at `old`.
    NotRolledBack { failure: Box<InstallError>, error: io::Error, old: std::path::PathBuf },
}

impl InstallError {
    /// This failure after the old program of `program` was to be put back (`rolled`, the rollback's result).
    pub(crate) fn rolled_back(self, rolled: io::Result<()>, program: &std::path::Path) -> InstallError {
        match rolled {
            Ok(()) => self,
            Err(error) => {
                let old = filemar_core::update::UpdateFile::Old(filemar_fs::ids::Pid::current()).next_to(program);
                InstallError::NotRolledBack { failure: Box::new(self), error, old }
            }
        }
    }
}

/// Why a started new program did not confirm that it runs.
#[derive(Debug)]
pub(crate) enum StartFailure {
    /// It ended first, with this status.
    Exited(ExitStatus),
    /// Waiting for it failed.
    Io(io::Error),
    /// It stayed silent for too long.
    NoAnswer,
}

impl fmt::Display for UpdateFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UpdateFailure::Update(e) => e.fmt(f),
            UpdateFailure::Install(e) => e.fmt(f),
        }
    }
}

impl fmt::Display for InstallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            InstallError::SaveTabs(e) => tf!("app.cannot_save_open_tabs", e),
            InstallError::Replace(e) => tf!("app.cannot_replace_program", e),
            InstallError::Stopped => t("app.update_install_stopped").to_owned(),
            InstallError::Start(e) => tf!("app.cannot_start_new_version", e),
            InstallError::DidNotStart(why) => tf!("app.new_version_did_not_start", why),
            InstallError::NotRolledBack { failure, error, old } => {
                // Not the text that says the old version is back.
                let failure = match failure.as_ref() {
                    InstallError::DidNotStart(why) => tf!("app.new_version_failed_to_start", why),
                    other => other.to_string(),
                };
                tf!("app.old_version_not_put_back", failure, error, old.display())
            }
        };
        f.write_str(&text)
    }
}

impl fmt::Display for StartFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StartFailure::Exited(status) => status.fmt(f),
            StartFailure::Io(e) => e.fmt(f),
            StartFailure::NoAnswer => f.write_str(t("app.new_version_no_answer")),
        }
    }
}
