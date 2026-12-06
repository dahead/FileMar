//! The protocols' errors as filemar keeps them: a server's status with its reply, a library's own error, a time-out.
//! A [`RemoteError`] travels inside the `io::Error` the `RemoteFs` interface returns (its kind chosen per error, so
//! the file operations tell "not found" and "denied" apart) and is worded where it is shown.

use filemar_i18n::t;
use russh_sftp::client::error::Error as SftpError;
use russh_sftp::protocol::StatusCode;
use std::fmt;
use std::io;
use suppaftp::{FtpError, Status};

#[derive(Debug)]
pub(crate) enum RemoteError {
    /// An FTP server refused a command: its status and its reply text.
    Ftp {
        status: Status,
        reply: String,
    },
    /// An SFTP server refused a request: its status code and its message.
    Sftp {
        code: StatusCode,
        message: String,
    },
    /// The FTP library failed (no refusal by the server).
    FtpLibrary(FtpError),
    /// The SFTP library failed (no refusal by the server).
    SftpLibrary(SftpError),
    Ssh(russh::Error),
    /// The TLS setup for FTPS failed.
    Tls(suppaftp::rustls::Error),
    TimedOut,
    NotFound,
    /// The server's name has no address.
    NoAddress,
    AgentAnswerTooLong,
}

impl RemoteError {
    /// An FTP library error as an `io::Error`; a failed connection stays the system's error.
    pub(crate) fn ftp(e: FtpError) -> io::Error {
        match e {
            FtpError::ConnectionError(e) => e,
            FtpError::UnexpectedResponse(r) => {
                let reply = String::from_utf8_lossy(&r.body).trim().to_owned();
                RemoteError::Ftp { status: r.status, reply }.into()
            }
            e => RemoteError::FtpLibrary(e).into(),
        }
    }

    pub(crate) fn sftp(e: SftpError) -> io::Error {
        match e {
            SftpError::Status(status) => {
                RemoteError::Sftp { code: status.status_code, message: status.error_message }.into()
            }
            SftpError::Timeout => RemoteError::TimedOut.into(),
            e => RemoteError::SftpLibrary(e).into(),
        }
    }

    /// An SSH library error as an `io::Error`; a failed connection stays the system's error.
    pub(crate) fn ssh(e: russh::Error) -> io::Error {
        match e {
            russh::Error::IO(e) => e,
            e => RemoteError::Ssh(e).into(),
        }
    }

    fn kind(&self) -> io::ErrorKind {
        match self {
            RemoteError::Ftp { status: Status::FileUnavailable, .. } => io::ErrorKind::NotFound,
            RemoteError::Ftp { status: Status::NotLoggedIn, .. } => io::ErrorKind::PermissionDenied,
            RemoteError::Sftp { code: StatusCode::NoSuchFile, .. } => io::ErrorKind::NotFound,
            RemoteError::Sftp { code: StatusCode::PermissionDenied, .. } => io::ErrorKind::PermissionDenied,
            RemoteError::Sftp { code: StatusCode::OpUnsupported, .. } => io::ErrorKind::Unsupported,
            RemoteError::TimedOut => io::ErrorKind::TimedOut,
            RemoteError::NotFound | RemoteError::NoAddress => io::ErrorKind::NotFound,
            _ => io::ErrorKind::Other,
        }
    }
}

impl From<RemoteError> for io::Error {
    fn from(e: RemoteError) -> Self {
        io::Error::new(e.kind(), e)
    }
}

impl fmt::Display for RemoteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RemoteError::Ftp { status, reply } if reply.is_empty() => write!(f, "FTP {}", status.code()),
            RemoteError::Ftp { reply, .. } => f.write_str(reply),
            RemoteError::Sftp { code, message } if message.is_empty() => code.fmt(f),
            RemoteError::Sftp { message, .. } => f.write_str(message),
            RemoteError::FtpLibrary(e) => e.fmt(f),
            RemoteError::SftpLibrary(e) => e.fmt(f),
            RemoteError::Ssh(e) => e.fmt(f),
            RemoteError::Tls(e) => e.fmt(f),
            RemoteError::TimedOut => f.write_str(t("remote.server_no_answer")),
            RemoteError::NotFound => f.write_str(t("common.not_found")),
            RemoteError::NoAddress => f.write_str(t("remote.address_not_resolved")),
            RemoteError::AgentAnswerTooLong => f.write_str(t("remote.agent_answer_too_long")),
        }
    }
}

impl std::error::Error for RemoteError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            RemoteError::FtpLibrary(e) => Some(e),
            RemoteError::SftpLibrary(e) => Some(e),
            RemoteError::Ssh(e) => Some(e),
            RemoteError::Tls(e) => Some(e),
            _ => None,
        }
    }
}

impl From<RemoteError> for filemar_fs::server::ConnectError {
    fn from(e: RemoteError) -> Self {
        io::Error::from(e).into()
    }
}
