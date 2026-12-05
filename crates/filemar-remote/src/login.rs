//! What a connect needs from the user: why it does ([`Problem`], carried inside the `io::Error` it returns) and
//! what the user gave ([`Login`], its password a [`Secret`]).

use filemar_i18n::t;
use std::fmt;
use std::io;
use std::path::PathBuf;
use zeroize::Zeroizing;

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

/// A password: its memory is wiped when it is dropped, and it never shows in `Debug` output (and has no
/// `Display`). Copies the protocol libraries (`russh`, `suppaftp`) and the dialog's text field make are not covered.
#[derive(Clone)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    pub fn new(text: String) -> Secret {
        Secret(Zeroizing::new(text))
    }

    /// The password's text, for the protocol that sends it.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("***")
    }
}

/// What the user gave for one connect.
#[derive(Clone, Debug, Default)]
pub struct Login {
    pub password: Option<Secret>,
    /// The fingerprint of an unknown host key the user accepted ([`Problem::UnknownHostKey`]).
    pub accept_host_key: Option<String>,
}
