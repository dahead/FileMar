//! An SMB server named without one of its shares (`smb://server`, `\\server`): nothing to connect yet, but its shares
//! can be listed, and each leads to the address of a folder ([`ServerAddress`]).

use super::{HostName, Scheme, Server, ServerAddress, ServerPath, UserName};
use std::fmt;

/// The server, with the user and port of the typed address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShareServer(Server<Scheme>);

impl ShareServer {
    pub(super) fn new(user: Option<UserName>, host: HostName, port: Option<u16>) -> ShareServer {
        ShareServer(Server { scheme: Scheme::Smb, user, host, port })
    }

    pub fn host(&self) -> &HostName {
        &self.0.host
    }

    /// The user typed into the address (`smb://alice@server`).
    pub fn user(&self) -> Option<&UserName> {
        self.0.user.as_ref()
    }

    /// The port typed into the address; `None` for SMB's own.
    pub fn port(&self) -> Option<u16> {
        self.0.port
    }

    /// The address of the share `name`.
    pub fn share(&self, name: &ShareName) -> ServerAddress {
        ServerAddress { server: self.0.clone(), path: ServerPath::normalized(name.as_str()) }
    }

    /// `address` is one of this server's shares, or a folder in one.
    pub fn holds(&self, address: &ServerAddress) -> bool {
        self.0 == address.server
    }
}

impl fmt::Display for ShareServer {
    /// `smb://user@server:port`, the URI GVfs lists the shares of.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// The name of a server's share: one plain name.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ShareName(Box<str>);

impl ShareName {
    /// `None` for a text that names no share.
    pub fn new(name: &str) -> Option<ShareName> {
        let valid = !matches!(name, "" | "." | "..") && !name.contains(['\\', '/']);
        valid.then(|| ShareName(name.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// A share the server keeps out of lists for users (`C$`, `IPC$`).
    pub fn is_hidden(&self) -> bool {
        self.0.ends_with('$')
    }
}

impl fmt::Display for ShareName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
