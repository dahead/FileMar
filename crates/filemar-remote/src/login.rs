//! What a connect needs from the user: why it does ([`Problem`], carried inside the `io::Error` it returns) and
//! what the user gave ([`Login`]).

use filemar_i18n::t;
use std::fmt;
use std::io;
use std::path::PathBuf;

/// Why a connection needs the user (carried inside the `io::Error` a connect returns; see [`problem`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The server wants a password; `wrong`: the one given was refused.
    NeedsPassword { wrong: bool },
    /// The server's host key is not in `known_hosts`: show it, connect again with it accepted.
    UnknownHostKey { algorithm: String, fingerprint: String },
    /// The server's host key differs from the one in `known_hosts` (`line`): refused, as `ssh` does.
    ChangedHostKey { fingerprint: String, file: PathBuf, line: usize },
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::NeedsPassword { wrong: false } => f.write_str(t("remote.needs_password")),
            Problem::NeedsPassword { wrong: true } => f.write_str(t("remote.wrong_password")),
            Problem::UnknownHostKey { .. } => f.write_str(t("remote.unknown_host_key")),
            Problem::ChangedHostKey { file, line, .. } => {
                f.write_str(&filemar_i18n::tf!("remote.host_key_changed", line, file.display()))
            }
        }
    }
}

impl std::error::Error for Problem {}

impl Problem {
    pub(crate) fn into_error(self) -> io::Error {
        let kind = match self {
            Problem::NeedsPassword { .. } => io::ErrorKind::PermissionDenied,
            _ => io::ErrorKind::ConnectionRefused,
        };
        io::Error::new(kind, self)
    }
}

/// The [`Problem`] inside an error of a connect, if that is why it failed.
pub fn problem(error: &io::Error) -> Option<&Problem> {
    error.get_ref()?.downcast_ref::<Problem>()
}

/// What the user gave for one connect.
#[derive(Clone, Debug, Default)]
pub struct Login {
    pub password: Option<String>,
    /// The fingerprint of an unknown host key the user accepted ([`Problem::UnknownHostKey`]).
    pub accept_host_key: Option<String>,
}
