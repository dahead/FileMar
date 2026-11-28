//! Server addresses of "Connect to server": `smb://server/share`, `\\server\share`, `dav(s)://host/path`,
//! `sftp://user@host/path`, `ftp(s)://host/path`. Windows connects SMB and WebDAV shares by UNC path
//! (`\\server\share`, `\\host@SSL@443\path`), Linux mounts the URI through GVfs; both come from the parsed
//! [`ServerAddress`]. SFTP, FTP and FTPS filemar speaks itself on both systems ([`ServerAddress::remote`]). Remembered servers keep the address and the user, never a password.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scheme {
    Smb,
    Dav,
    Davs,
    Sftp,
    Ftp,
    Ftps,
}

impl Scheme {
    pub fn name(self) -> &'static str {
        match self {
            Scheme::Smb => "smb",
            Scheme::Dav => "dav",
            Scheme::Davs => "davs",
            Scheme::Sftp => "sftp",
            Scheme::Ftp => "ftp",
            Scheme::Ftps => "ftps",
        }
    }

    fn parse(name: &str) -> Option<Scheme> {
        Some(match name.to_ascii_lowercase().as_str() {
            "smb" | "cifs" => Scheme::Smb,
            "dav" | "webdav" | "http" => Scheme::Dav,
            "davs" | "webdavs" | "https" => Scheme::Davs,
            "sftp" | "ssh" => Scheme::Sftp,
            "ftp" => Scheme::Ftp,
            "ftps" | "ftpes" => Scheme::Ftps,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerAddress {
    pub scheme: Scheme,
    pub host: String,
    pub port: Option<u16>,
    /// The path on the server without leading or trailing `/` (`share/folder`).
    pub path: String,
    /// A user named in the address (`sftp://alice@host`).
    pub user: Option<String>,
}

/// Why an address cannot be used (message ids).
pub(crate) const NEEDS_SCHEME: &str = crate::tr_mark!("connect.address_needs_scheme");
pub(crate) const UNKNOWN_SCHEME: &str = crate::tr_mark!("connect.unknown_scheme");
pub(crate) const NEEDS_HOST: &str = crate::tr_mark!("connect.address_needs_server");
pub(crate) const NEEDS_SHARE: &str = crate::tr_mark!("connect.smb_needs_share");

impl ServerAddress {
    /// Parses what the user typed; the error is a message id.
    pub fn parse(text: &str) -> Result<ServerAddress, &'static str> {
        let text = text.trim();
        let (scheme, rest) = if let Some(unc) = text.strip_prefix(r"\\").or_else(|| text.strip_prefix("//")) {
            (Scheme::Smb, unc.replace('\\', "/"))
        } else {
            let (name, rest) = text.split_once("://").ok_or(NEEDS_SCHEME)?;
            (Scheme::parse(name).ok_or(UNKNOWN_SCHEME)?, rest.to_owned())
        };
        let (authority, path) = rest.split_once('/').unwrap_or((&rest, ""));
        let (user, host_port) = match authority.rsplit_once('@') {
            Some((user, host)) => (Some(user.to_owned()).filter(|u| !u.is_empty()), host),
            None => (None, authority),
        };
        let (host, port) = match host_port.rsplit_once(':') {
            Some((host, port)) if !host.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => {
                (host, port.parse().ok())
            }
            _ => (host_port, None),
        };
        if host.is_empty() {
            return Err(NEEDS_HOST);
        }
        let path = path.trim_matches('/').to_owned();
        if scheme == Scheme::Smb && path.is_empty() {
            return Err(NEEDS_SHARE);
        }
        Ok(ServerAddress { scheme, host: host.to_owned(), port, path, user })
    }

    /// The URI GVfs mounts (`smb://server/share/folder`).
    pub fn uri(&self) -> String {
        let user = self.user.as_deref().map(|u| format!("{u}@")).unwrap_or_default();
        let port = self.port.map(|p| format!(":{p}")).unwrap_or_default();
        let path = if self.path.is_empty() { String::new() } else { format!("/{}", self.path) };
        format!("{}://{user}{}{port}{path}", self.scheme.name(), self.host)
    }

    /// The UNC path Windows connects (SMB and WebDAV only): `\\server\share\folder`, `\\host@8080\path`,
    /// `\\host@SSL\path` (WebDAV's root is `DavWWWRoot`).
    pub fn unc(&self) -> Option<String> {
        let host = match (self.scheme, self.port) {
            (Scheme::Smb, _) => self.host.clone(),
            (Scheme::Dav, None) => self.host.clone() + "@80",
            (Scheme::Dav, Some(p)) => format!("{}@{p}", self.host),
            (Scheme::Davs, None | Some(443)) => self.host.clone() + "@SSL",
            (Scheme::Davs, Some(p)) => format!("{}@SSL@{p}", self.host),
            (Scheme::Sftp | Scheme::Ftp | Scheme::Ftps, _) => return None,
        };
        let path = if self.path.is_empty() { "DavWWWRoot".to_owned() } else { self.path.replace('/', "\\") };
        Some(format!(r"\\{host}\{path}"))
    }

    /// The folder filemar opens itself for an SFTP, FTP or FTPS address (`user` replaces the address's user when
    /// not empty); `None` for the protocols the system connects.
    pub fn remote(&self, user: &str) -> Option<crate::remote::RemotePath> {
        use crate::remote::{Protocol, RemotePath, Server};
        let protocol = match self.scheme {
            Scheme::Sftp => Protocol::Sftp,
            Scheme::Ftp => Protocol::Ftp,
            Scheme::Ftps => Protocol::Ftps,
            _ => return None,
        };
        let user = if user.is_empty() { self.user.clone().unwrap_or_default() } else { user.to_owned() };
        let server = Server { protocol, user, host: self.host.to_ascii_lowercase(), port: self.port };
        Some(RemotePath { server, path: format!("/{}", self.path) })
    }

    /// `server` or `share on server`, for lists.
    pub fn title(&self) -> String {
        match self.path.split('/').next().filter(|s| !s.is_empty()) {
            Some(share) => crate::tf!("connect.share_on_server", share, self.host),
            None => self.host.clone(),
        }
    }

    /// The scheme and host as GVfs names its mounts (`smb://server`), to tell a remembered server is connected.
    pub fn mount_key(&self) -> String {
        format!("{}://{}", self.scheme.name(), self.host.to_lowercase())
    }
}

/// A server the user asked to remember: shown dimmed in Network until connected.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RememberedServer {
    pub address: String,
    pub user: String,
}
