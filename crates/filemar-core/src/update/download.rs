//! Why a download failed, as the platform's downloader reports it: the server's HTTP status (404: nothing is
//! published at the address), the download program's own words, a failed write, a cancel. Worded where shown.

use filemar_fs::control::Cancelled;
use filemar_i18n::{t, tf};
use std::fmt;
use std::io;
use std::process::ExitStatus;

#[derive(Debug)]
pub enum DownloadError {
    /// The server has nothing at the address (HTTP 404): for a release, none is published yet.
    NotFound,
    /// The server answered with this other HTTP error status.
    Http(u16),
    /// No program to download with (Linux: neither `curl` nor `wget` is installed).
    NoTool,
    /// The download program gave no output to read.
    NoOutput,
    /// The download program failed and said why, in its own words.
    ToolSaid(String),
    /// The download program ended with this status and said nothing.
    ToolExited(ExitStatus),
    Io(io::Error),
    Cancelled,
}

impl From<io::Error> for DownloadError {
    fn from(e: io::Error) -> Self {
        if Cancelled::is(&e) { DownloadError::Cancelled } else { DownloadError::Io(e) }
    }
}

impl fmt::Display for DownloadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DownloadError::NotFound => f.write_str(&tf!("platform.http_status", 404)),
            DownloadError::Http(status) => f.write_str(&tf!("platform.http_status", status)),
            DownloadError::NoTool => f.write_str(t("platform.no_curl_wget")),
            DownloadError::NoOutput => f.write_str(t("platform.download_no_output")),
            DownloadError::ToolSaid(text) => f.write_str(text),
            DownloadError::ToolExited(status) => {
                let code = status.code().map_or_else(|| status.to_string(), |code| code.to_string());
                f.write_str(&tf!("platform.download_program_failed", code))
            }
            DownloadError::Io(e) => e.fmt(f),
            DownloadError::Cancelled => f.write_str(t("update.update_was_cancelled")),
        }
    }
}

impl std::error::Error for DownloadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            DownloadError::Io(e) => Some(e),
            _ => None,
        }
    }
}
