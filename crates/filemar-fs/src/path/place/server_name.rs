//! The name of a server whose shares a share list shows (`\\nas`), as the system and the user write it (the case
//! kept: the share list's text stays as it was stored).

use std::fmt;

/// A server name of a share list: not empty, without a path separator, not a device or verbatim prefix (`\\?\`,
/// `\\.\`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ServerName(Box<str>);

impl ServerName {
    /// `None` for a text that is no server name.
    pub fn new(name: &str) -> Option<ServerName> {
        let valid = !name.is_empty() && !name.contains(['\\', '/']) && !name.starts_with(['?', '.']);
        valid.then(|| ServerName(name.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ServerName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
