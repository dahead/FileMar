//! Server addresses of "Connect to server": `smb://server/share`, `\\server\share`, `dav(s)://host/path`,
//! `sftp://user@host/path`, `ftp(s)://host/path`. Windows connects SMB and WebDAV shares by UNC path
//! (`\\server\share`, `\\host@SSL@443\path`), Linux mounts the URI through GVfs; both come from the parsed
//! [`ServerAddress`]. SFTP, FTP and FTPS filemar speaks itself on both systems ([`ServerAddress::remote`]).

use super::{RemotePath, Scheme, Server, ServerPath, ShareServer, UserName};
use crate::path::{HostName, ServerName, UncPath};
use std::fmt;

/// A server and a folder on it, as the user typed them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerAddress {
    pub server: Server<Scheme>,
    pub path: ServerPath,
}

/// What a typed address names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectTarget {
    /// A folder on a server, which can be connected.
    Folder(ServerAddress),
    /// An SMB server without a share: one of its shares has to be chosen first.
    Shares(ShareServer),
}

/// Why typed text is no server address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddressError {
    /// No `scheme://` and no `\\server`.
    NeedsScheme,
    UnknownScheme,
    /// No server name (`sftp:///x`).
    NeedsHost,
    /// An SMB address without a share (`smb://server`).
    NeedsShare,
}

impl AddressError {
    fn message_id(self) -> &'static str {
        match self {
            AddressError::NeedsScheme => filemar_i18n::tr_mark!("connect.address_needs_scheme"),
            AddressError::UnknownScheme => filemar_i18n::tr_mark!("connect.unknown_scheme"),
            AddressError::NeedsHost => filemar_i18n::tr_mark!("connect.address_needs_server"),
            AddressError::NeedsShare => filemar_i18n::tr_mark!("connect.smb_needs_share"),
        }
    }
}

impl fmt::Display for AddressError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(filemar_i18n::t(self.message_id()))
    }
}

impl std::error::Error for AddressError {}

impl fmt::Display for ServerAddress {
    /// The address in its canonical spelling (`smb://server/share`, `sftp://user@host:2222/path`): what a typed
    /// address is stored as, read back by [`ServerAddress::parse`].
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.uri())
    }
}

impl std::str::FromStr for ServerAddress {
    type Err = AddressError;

    fn from_str(text: &str) -> Result<ServerAddress, AddressError> {
        ServerAddress::parse(text)
    }
}

impl serde::Serialize for ServerAddress {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> serde::Deserialize<'de> for ServerAddress {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<ServerAddress, D::Error> {
        let text = <String as serde::Deserialize>::deserialize(d)?;
        ServerAddress::parse(&text).map_err(|e| serde::de::Error::custom(format!("{e:?}")))
    }
}

impl From<RemotePath> for ServerAddress {
    /// The address of a folder filemar opens itself.
    fn from(at: RemotePath) -> ServerAddress {
        let Server { scheme, user, host, port } = at.server;
        ServerAddress { server: Server { scheme: scheme.into(), user, host, port }, path: at.path }
    }
}

impl ConnectTarget {
    /// Parses what the user typed.
    pub fn parse(text: &str) -> Result<ConnectTarget, AddressError> {
        let text = text.trim();
        let (scheme, rest) = if let Some(unc) = text.strip_prefix(r"\\").or_else(|| text.strip_prefix("//")) {
            (Scheme::Smb, unc.replace('\\', "/"))
        } else {
            let (name, rest) = text.split_once("://").ok_or(AddressError::NeedsScheme)?;
            (Scheme::parse(name).ok_or(AddressError::UnknownScheme)?, rest.to_owned())
        };
        let (authority, path) = rest.split_once('/').unwrap_or((&rest, ""));
        let (user, host_port) = match authority.rsplit_once('@') {
            Some((user, host)) => (UserName::new(user), host),
            None => (None, authority),
        };
        let (host, port) = match host_port.rsplit_once(':') {
            Some((host, port)) if !host.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => {
                (host, port.parse().ok())
            }
            _ => (host_port, None),
        };
        let host = HostName::new(host).ok_or(AddressError::NeedsHost)?;
        let path = ServerPath::normalized(path);
        if scheme == Scheme::Smb && path.is_root() {
            return Ok(ConnectTarget::Shares(ShareServer::new(user, host, port)));
        }
        Ok(ConnectTarget::Folder(ServerAddress { server: Server { scheme, user, host, port }, path }))
    }
}

impl ServerAddress {
    /// Parses the address of a folder.
    pub fn parse(text: &str) -> Result<ServerAddress, AddressError> {
        match ConnectTarget::parse(text)? {
            ConnectTarget::Folder(address) => Ok(address),
            ConnectTarget::Shares(_) => Err(AddressError::NeedsShare),
        }
    }

    /// The URI GVfs mounts (`smb://server/share/folder`).
    pub fn uri(&self) -> String {
        match self.path.is_root() {
            true => self.server.to_string(),
            false => format!("{}{}", self.server, self.path),
        }
    }

    /// The UNC path Windows connects (SMB and WebDAV only): `\\server\share\folder`, `\\host@8080\path`,
    /// `\\host@SSL\path` (WebDAV's root is `DavWWWRoot`).
    pub fn unc(&self) -> Option<UncPath> {
        let host = self.server.host.as_str();
        let host = match (self.server.scheme, self.server.port) {
            (Scheme::Smb, _) => host.to_owned(),
            (Scheme::Dav, None) => format!("{host}@80"),
            (Scheme::Dav, Some(p)) => format!("{host}@{p}"),
            (Scheme::Davs, None | Some(443)) => format!("{host}@SSL"),
            (Scheme::Davs, Some(p)) => format!("{host}@SSL@{p}"),
            (Scheme::Sftp | Scheme::Ftp | Scheme::Ftps, _) => return None,
        };
        let mut parts = self.path.parts();
        let share = parts.next().unwrap_or("DavWWWRoot");
        UncPath::new(ServerName::new(&host)?, share, parts)
    }

    /// The folder filemar opens itself for an SFTP, FTP or FTPS address (`user` replaces the address's user when
    /// given); `None` for the schemes the system connects.
    pub fn remote(&self, user: Option<UserName>) -> Option<RemotePath> {
        let Server { scheme, user: typed, host, port } = &self.server;
        let user = user.or_else(|| typed.clone());
        let server = Server { scheme: scheme.protocol()?, user, host: host.clone(), port: *port };
        Some(RemotePath { server, path: self.path.clone() })
    }

    /// `server` or `share on server`, for lists.
    pub fn title(&self) -> String {
        match self.path.parts().next() {
            Some(share) => filemar_i18n::tf!("connect.share_on_server", share, self.server.host),
            None => self.server.host.to_string(),
        }
    }
}
