//! Server addresses of "Connect to server": `smb://server/share`, `\\server\share`, `dav(s)://host/path`,
//! `sftp://user@host/path`, `ftp(s)://host/path`. Windows connects SMB and WebDAV shares by UNC path
//! (`\\server\share`, `\\host@SSL@443\path`), Linux mounts the URI through GVfs; both come from the parsed
//! [`ServerAddress`]. SFTP, FTP and FTPS filemar speaks itself on both systems ([`ServerAddress::remote`]).

use super::{RemotePath, Scheme, Server, ServerPath, UserName};
use crate::path::HostName;
use std::fmt;

/// A server and a folder on it, as the user typed them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerAddress {
    pub server: Server<Scheme>,
    pub path: ServerPath,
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

/// The scheme and host of a mount, as GVfs names its mounts (`smb://server`) or Windows a connected share
/// (`\\server\share`), compared without case: tells a remembered server is connected.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MountKey(String);

impl MountKey {
    /// The key of a mount the system lists (its URI or UNC path).
    pub fn of_mount(text: &str) -> MountKey {
        MountKey(text.to_lowercase())
    }
}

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

impl ServerAddress {
    /// Parses what the user typed.
    pub fn parse(text: &str) -> Result<ServerAddress, AddressError> {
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
            return Err(AddressError::NeedsShare);
        }
        Ok(ServerAddress { server: Server { scheme, user, host, port }, path })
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
    pub fn unc(&self) -> Option<String> {
        let host = self.server.host.as_str();
        let host = match (self.server.scheme, self.server.port) {
            (Scheme::Smb, _) => host.to_owned(),
            (Scheme::Dav, None) => format!("{host}@80"),
            (Scheme::Dav, Some(p)) => format!("{host}@{p}"),
            (Scheme::Davs, None | Some(443)) => format!("{host}@SSL"),
            (Scheme::Davs, Some(p)) => format!("{host}@SSL@{p}"),
            (Scheme::Sftp | Scheme::Ftp | Scheme::Ftps, _) => return None,
        };
        let path = match self.path.is_root() {
            true => "DavWWWRoot".to_owned(),
            false => self.path.parts().collect::<Vec<_>>().join("\\"),
        };
        Some(format!(r"\\{host}\{path}"))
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

    /// The mount this address's server is, once the system connected it (`smb://server`).
    pub fn mount_key(&self) -> MountKey {
        MountKey::of_mount(&format!("{}://{}", self.server.scheme.name(), self.server.host))
    }

    /// The mount of the UNC path Windows connects for this address.
    pub fn unc_mount_key(&self) -> Option<MountKey> {
        self.unc().as_deref().map(MountKey::of_mount)
    }
}
