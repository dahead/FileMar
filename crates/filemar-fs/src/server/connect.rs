//! Why connecting a server failed: a [`ConnectProblem`] the user can solve (a password, an unknown host key), or a
//! failure of the connection itself. Worded by `Display` where the error is shown.

use crate::transfer::IoFailure;
use filemar_i18n::{t, tf, tn};
use std::fmt;
use std::io;
use std::path::PathBuf;

/// An SSH host key's SHA-256 fingerprint and the key's algorithm (`ssh-ed25519`, as SSH names it). Shown as `ssh`
/// shows it: `SHA256:` and the digest in unpadded Base64.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct HostKeyFingerprint {
    algorithm: String,
    sha256: [u8; 32],
}

impl HostKeyFingerprint {
    pub fn new(algorithm: String, sha256: [u8; 32]) -> HostKeyFingerprint {
        HostKeyFingerprint { algorithm, sha256 }
    }

    /// The key's algorithm, as SSH names it.
    pub fn algorithm(&self) -> &str {
        &self.algorithm
    }
}

impl fmt::Display for HostKeyFingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        f.write_str("SHA256:")?;
        for chunk in self.sha256.chunks(3) {
            let bits = chunk.iter().enumerate().fold(0u32, |acc, (i, &b)| acc | u32::from(b) << (16 - 8 * i));
            for i in 0..=chunk.len() {
                let digit = (bits >> (18 - 6 * i)) & 0x3F;
                write!(f, "{}", char::from(DIGITS[digit as usize]))?;
            }
        }
        Ok(())
    }
}

/// Whether a password went with the connect the server refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasswordAttempt {
    NoneGiven,
    /// The password given (or the user name) was not accepted.
    Refused,
}

/// Why a connect needs the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectProblem {
    /// The server wants a password. `locked_keys`: SSH key files that were not tried because a passphrase
    /// protects them (the SSH agent can hold them unlocked).
    NeedsPassword { attempt: PasswordAttempt, locked_keys: Vec<PathBuf> },
    /// The server's host key is not in `known_hosts`: show it, connect again with it accepted.
    UnknownHostKey(HostKeyFingerprint),
    /// The server's host key differs from the one at `line` of `file` (`known_hosts`): refused, as `ssh` does.
    ChangedHostKey { key: HostKeyFingerprint, file: PathBuf, line: usize },
}

impl fmt::Display for ConnectProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConnectProblem::NeedsPassword { attempt, locked_keys } => {
                f.write_str(match attempt {
                    PasswordAttempt::NoneGiven => t("remote.needs_password"),
                    PasswordAttempt::Refused => t("remote.wrong_password"),
                })?;
                if !locked_keys.is_empty() {
                    let keys: Vec<String> = locked_keys.iter().map(|k| k.display().to_string()).collect();
                    write!(f, ". {}", tn!("remote.keys_need_passphrase", keys.len(), keys.join(", ")))?;
                }
                Ok(())
            }
            ConnectProblem::UnknownHostKey(_) => f.write_str(t("remote.unknown_host_key")),
            ConnectProblem::ChangedHostKey { file, line, .. } => {
                f.write_str(&tf!("remote.host_key_changed", line, file.display()))
            }
        }
    }
}

impl std::error::Error for ConnectProblem {}

/// Why connecting a server failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectError {
    /// The user has to act first.
    NeedsUser(ConnectProblem),
    /// The connection itself failed (the network's, the server's or the protocol's reason).
    Failed(IoFailure),
}

impl ConnectError {
    /// How the error reads as an [`io::ErrorKind`], for the callers that pass it on as an `io::Error`.
    pub fn kind(&self) -> io::ErrorKind {
        match self {
            ConnectError::NeedsUser(ConnectProblem::NeedsPassword { .. }) => io::ErrorKind::PermissionDenied,
            ConnectError::NeedsUser(_) => io::ErrorKind::ConnectionRefused,
            ConnectError::Failed(e) => e.kind(),
        }
    }
}

impl From<io::Error> for ConnectError {
    fn from(e: io::Error) -> Self {
        ConnectError::Failed(e.into())
    }
}

impl From<ConnectProblem> for ConnectError {
    fn from(problem: ConnectProblem) -> Self {
        ConnectError::NeedsUser(problem)
    }
}

/// For callers whose result is an `io::Result`: the error keeps its wording, nobody reads it back.
impl From<ConnectError> for io::Error {
    fn from(e: ConnectError) -> Self {
        io::Error::new(e.kind(), e)
    }
}

impl fmt::Display for ConnectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConnectError::NeedsUser(problem) => problem.fmt(f),
            ConnectError::Failed(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for ConnectError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ConnectError::NeedsUser(problem) => Some(problem),
            ConnectError::Failed(e) => Some(e),
        }
    }
}
