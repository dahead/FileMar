//! Remote folders spoken by filemar itself, on Linux and Windows alike: SFTP (`russh`, `russh-sftp`) and FTP / FTPS
//! (`suppaftp` with rustls). [`hub`] keeps one connection per server, shared by every tab and job, and closes it
//! when it has been idle for a while; core `remote` holds the paths, the `RemoteFs` interface and the transfers.
//!
//! Logins: SSH keys from the SSH agent (`Network::ssh_agent`) and from `~/.ssh` (`~/.ssh/config` host entries
//! apply), then a password. Host keys are checked against `~/.ssh/known_hosts` like `ssh` does: an unknown key is a
//! [`Problem::UnknownHostKey`] the user must accept ([`Login::accept_host_key`]; it is then added to the file), a
//! changed one is refused. Passwords are kept in memory while filemar runs (to connect again after an idle close)
//! and never written anywhere.
#![allow(
    clippy::multiple_inherent_impl,
    clippy::partial_pub_fields,
    clippy::print_stderr,
    unreachable_pub,
    reason = "migrated in M4"
)]

mod agent;
mod ftp;
mod ftp_list;
mod pool;
mod runtime;
mod sftp;
mod sftp_auth;

pub use pool::{Hub, hub};

use filemar_core::i18n::t;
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
                f.write_str(&filemar_core::tf!("remote.host_key_changed", line, file.display()))
            }
        }
    }
}

impl std::error::Error for Problem {}

impl Problem {
    fn into_error(self) -> io::Error {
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

/// Where the SSH files are and whether to ask the agent (tests use their own folder and no agent).
#[derive(Clone, Debug)]
pub struct Env {
    pub home: PathBuf,
    pub agent: bool,
}

impl Env {
    /// The user's home folder and agent.
    pub fn system() -> Env {
        Env { home: std::env::home_dir().unwrap_or_default(), agent: true }
    }

    fn ssh_dir(&self) -> PathBuf {
        self.home.join(".ssh")
    }

    /// The local user name (the SSH default user).
    fn user_name() -> String {
        std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_default()
    }
}

/// An error of a protocol library as an `io::Error`.
fn other(e: impl fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}

/// `TimedOut` with the text the user reads.
fn timed_out() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, filemar_core::i18n::t("remote.server_no_answer"))
}
