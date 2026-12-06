//! Where the user's SSH files are, for every protocol that reads them.

use filemar_fs::server::UserName;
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
