//! Why checking for, downloading or preparing an update failed.

use super::download::DownloadError;
use super::release::{Target, Version};
use super::signature::SignatureError;
use super::tar::TarError;
use filemar_fs::control::Cancelled;
use filemar_i18n::t;
use filemar_i18n::tf;
use std::fmt;
use std::io;
use std::path::PathBuf;

#[derive(Debug)]
pub enum UpdateError {
    Cancelled,
    Io(io::Error),
    /// Only https addresses are used (file paths only from an update file on a share or disk): the refused one.
    NotHttps(String),
    /// The update file is no valid JSON.
    Damaged(serde_json::Error),
    /// The release description of the GitHub release is no valid JSON.
    ReleaseJson(serde_json::Error),
    /// A text read from a source is not UTF-8.
    NotText(std::string::FromUtf8Error),
    BadVersion(String),
    /// The update file is for another target (found as written, this build's).
    OtherTarget(String, Target),
    NoPackage(Version),
    /// A package without address or valid checksums.
    Incomplete,
    /// A package without the name of the program inside it.
    NoProgramName,
    /// The downloaded package does not match its checksum.
    PackageDamaged,
    /// The program taken from the package does not match its checksum.
    ProgramMismatch,
    /// The package does not contain the program of this name.
    Missing(String),
    Archive(zip::result::ZipError),
    /// The `.tar.gz` package cannot be read.
    Tar(TarError),
    Signature(SignatureError),
    /// The update file has no signature, or it could not be read (why).
    Unsigned(Option<Box<UpdateError>>),
    /// The program's folder cannot be written.
    NoWritePermission(PathBuf),
    Download(DownloadError),
    /// The previous check of this source has not returned yet.
    StillProbing,
    /// A source's error, with the source's name.
    Source(String, Box<UpdateError>),
    /// No source answered: each one's error.
    NoSource(Vec<UpdateError>),
    /// No source offered a newer release that could be used, and some answered with one that was refused (wrong
    /// signature, unsigned, unknown key, another target): their errors.
    Refused(Vec<UpdateError>),
}

impl UpdateError {
    /// The source answered (its update file was read), and what it offered was refused; false when it could not
    /// be reached or was not asked.
    pub fn source_answered(&self) -> bool {
        match self {
            UpdateError::Cancelled
            | UpdateError::Io(_)
            | UpdateError::Download(_)
            | UpdateError::StillProbing
            | UpdateError::NoSource(_) => false,
            UpdateError::Source(_, e) => e.source_answered(),
            _ => true,
        }
    }
}

impl From<io::Error> for UpdateError {
    fn from(e: io::Error) -> Self {
        if Cancelled::is(&e) { UpdateError::Cancelled } else { UpdateError::Io(e) }
    }
}

impl From<DownloadError> for UpdateError {
    fn from(e: DownloadError) -> Self {
        match e {
            DownloadError::Cancelled => UpdateError::Cancelled,
            e => UpdateError::Download(e),
        }
    }
}

impl From<SignatureError> for UpdateError {
    fn from(e: SignatureError) -> Self {
        UpdateError::Signature(e)
    }
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            UpdateError::Cancelled => t("update.update_was_cancelled").to_owned(),
            UpdateError::Download(e) => tf!("update.download_failed", e),
            UpdateError::Io(e) => e.to_string(),
            UpdateError::NotHttps(address) => tf!("update.updates_only_downloaded_over", address),
            UpdateError::Damaged(e) => tf!("update.release_notes_damaged", e),
            UpdateError::ReleaseJson(e) => e.to_string(),
            UpdateError::NotText(e) => e.to_string(),
            UpdateError::BadVersion(version) => tf!("update.invalid_version_release_notes", version),
            UpdateError::OtherTarget(found, wanted) => tf!("update.manifest_other_target", found, wanted),
            UpdateError::NoPackage(version) => tf!("update.version_has_no_package", version),
            UpdateError::Incomplete => t("update.release_notes_contain_no").to_owned(),
            UpdateError::NoProgramName => t("update.release_notes_do_not").to_owned(),
            UpdateError::PackageDamaged => t("update.downloaded_package_damaged_has").to_owned(),
            UpdateError::ProgramMismatch => t("update.program_package_does_not").to_owned(),
            UpdateError::Missing(exe) => tf!("update.package_does_not_contain", exe),
            UpdateError::Archive(e) => e.to_string(),
            UpdateError::Tar(e) => e.to_string(),
            UpdateError::Signature(e) => e.to_string(),
            UpdateError::Unsigned(None) => t("update.update_has_no_signature").to_owned(),
            // Unreachable is not the same as unsigned, but the update is refused either way: say why.
            UpdateError::Unsigned(Some(why)) => format!("{} ({why})", t("update.update_has_no_signature")),
            UpdateError::NoWritePermission(folder) => tf!("update.no_write_permission_program", folder.display()),
            UpdateError::StillProbing => t("update.source_still_not_answering").to_owned(),
            UpdateError::Source(source, e) => format!("{source}: {e}"),
            UpdateError::NoSource(errors) => listed(t("update.no_update_source_could"), errors),
            UpdateError::Refused(errors) => listed(t("update.source_update_refused"), errors),
        };
        f.write_str(&text)
    }
}

/// `head`, then each error on a line of its own.
fn listed(head: &str, errors: &[UpdateError]) -> String {
    let mut text = head.to_owned();
    for e in errors {
        text.push('\n');
        text.push_str(&e.to_string());
    }
    text
}

impl std::error::Error for UpdateError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            UpdateError::Io(e) => Some(e),
            UpdateError::Download(e) => Some(e),
            UpdateError::Damaged(e) | UpdateError::ReleaseJson(e) => Some(e),
            UpdateError::Archive(e) => Some(e),
            UpdateError::Tar(e) => Some(e),
            UpdateError::Signature(e) => Some(e),
            UpdateError::Unsigned(Some(e)) | UpdateError::Source(_, e) => Some(e.as_ref()),
            _ => None,
        }
    }
}
