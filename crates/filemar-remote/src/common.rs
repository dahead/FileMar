//! Helpers every protocol shares: where the SSH files are, and errors as the user reads them.

use filemar_fs::server::UserName;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

/// Where the user's SSH files are.
#[derive(Clone, Debug)]
pub struct Env {
    home: PathBuf,
}

impl Env {
    /// The user's home folder.
    pub fn system() -> Env {
        Env { home: std::env::home_dir().unwrap_or_default() }
    }

    pub(crate) fn home(&self) -> &Path {
        &self.home
    }

    pub(crate) fn ssh_dir(&self) -> PathBuf {
        self.home.join(".ssh")
    }

    /// The local user name (the SSH default user), if the environment names one.
    pub(crate) fn user_name() -> Option<UserName> {
        std::env::var("USER").or_else(|_| std::env::var("USERNAME")).ok().and_then(|name| UserName::new(&name))
    }
}

/// An error of a protocol library as an `io::Error`.
pub(crate) fn other(e: impl fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}

/// `TimedOut` with the text the user reads.
pub(crate) fn timed_out() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, filemar_i18n::t("remote.server_no_answer"))
}
