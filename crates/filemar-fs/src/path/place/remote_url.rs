//! Paths of remote folders: `sftp://user@host:port/path`, `ftp://…`, `ftps://…` (explicit TLS). Where they still
//! travel as `PathBuf`s (tabs, history, favorites, session), joining a name with the platform's separator must keep
//! them valid: [`RemotePath::parse`] reads `\` as `/` where `\` is the separator (Windows). The
//! path on the server is absolute (`/` is the server's root); an address without a path is the root.

use super::server::{HostName, Protocol, Server, UserName};
use super::server_path::ServerPath;
use crate::path::FileName;
use std::fmt;
use std::path::{MAIN_SEPARATOR, Path, PathBuf};

/// A folder or file on a server.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RemotePath {
    pub server: Server,
    pub path: ServerPath,
}

/// Whether `path` starts with a server's scheme (no allocation): the place parser's first look.
pub(super) fn is_remote(path: &Path) -> bool {
    path.to_str().is_some_and(|s| scheme_len(s).is_some())
}

/// Length of `sftp://` (etc.) at the start of `s`.
fn scheme_len(s: &str) -> Option<usize> {
    let head = &s.as_bytes()[..s.len().min(8)];
    let end = head.windows(3).position(|w| w == b"://")?;
    Protocol::from_name(&s[..end]).map(|_| end + 3)
}

impl RemotePath {
    /// A remote path (see the module), else `None`.
    pub fn parse(path: &Path) -> Option<RemotePath> {
        Self::parse_str(path.to_str()?)
    }

    /// Like [`RemotePath::parse`] for typed text (also `ssh://`, `scp://`, `ftpes://`).
    pub fn parse_str(text: &str) -> Option<RemotePath> {
        let text = text.trim();
        let start = scheme_len(text)?;
        let protocol = Protocol::from_name(&text[..start - 3])?;
        let rest = &text[start..];
        let rest = if MAIN_SEPARATOR == '\\' { rest.replace('\\', "/") } else { rest.to_owned() };
        let (authority, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest.as_str(), "/"),
        };
        let (user, host_port) = match authority.rsplit_once('@') {
            Some((user, host)) => (user, host),
            None => ("", authority),
        };
        let (host, port) = match host_port.rsplit_once(':') {
            Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => {
                (host, Some(port.parse().ok()?))
            }
            _ => (host_port, None),
        };
        if host.contains(['[', ']', ' ']) {
            return None;
        }
        let server = Server { scheme: protocol, user: UserName::new(user), host: HostName::new(host)?, port };
        Some(RemotePath { server, path: ServerPath::normalized(path) })
    }

    /// The root folder of `server`.
    pub fn root(server: Server) -> RemotePath {
        RemotePath { server, path: ServerPath::root() }
    }

    /// The path as filemar keeps it (`sftp://user@host/home/user`).
    pub fn to_path(&self) -> PathBuf {
        PathBuf::from(self.to_string())
    }

    pub fn is_root(&self) -> bool {
        self.path.is_root()
    }

    /// The item `name` in this folder.
    pub fn join(&self, name: &FileName) -> RemotePath {
        RemotePath { server: self.server.clone(), path: self.path.join(name) }
    }

    /// The folder this item is in; `None` for the root.
    pub fn parent(&self) -> Option<RemotePath> {
        Some(RemotePath { server: self.server.clone(), path: self.path.parent()? })
    }

    /// Where this path is after `from` (on the same server) was renamed or moved to `to`; `None` when it is
    /// neither `from` nor below it, or on another server.
    pub fn rebased(&self, from: &RemotePath, to: &RemotePath) -> Option<RemotePath> {
        if self.server != from.server || from.server != to.server {
            return None;
        }
        Some(RemotePath { server: self.server.clone(), path: self.path.rebased(&from.path, &to.path)? })
    }

    /// The last part of the path (the host for the root).
    pub fn name(&self) -> &str {
        self.path.name().unwrap_or(self.server.host.as_str())
    }
}

impl fmt::Display for RemotePath {
    /// `sftp://user@host/home/user`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.server, self.path)
    }
}
