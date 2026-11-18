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
pub const NEEDS_SCHEME: &str = crate::tr_mark!("connect.address_needs_scheme");
pub const UNKNOWN_SCHEME: &str = crate::tr_mark!("connect.unknown_scheme");
pub const NEEDS_HOST: &str = crate::tr_mark!("connect.address_needs_server");
pub const NEEDS_SHARE: &str = crate::tr_mark!("connect.smb_needs_share");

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smb_addresses_both_ways() {
        let a = ServerAddress::parse(r"\\nas\data\photos").unwrap();
        assert_eq!((a.scheme, a.host.as_str(), a.path.as_str()), (Scheme::Smb, "nas", "data/photos"));
        assert_eq!(a.uri(), "smb://nas/data/photos");
        assert_eq!(a.unc().unwrap(), r"\\nas\data\photos");
        let b = ServerAddress::parse("smb://alice@nas/data/").unwrap();
        assert_eq!((b.user.as_deref(), b.path.as_str()), (Some("alice"), "data"));
        assert_eq!(b.unc().unwrap(), r"\\nas\data");
        assert_eq!(ServerAddress::parse("smb://nas"), Err(NEEDS_SHARE));
        assert_eq!(b.mount_key(), "smb://nas");
    }

    #[test]
    fn webdav_to_unc() {
        let a = ServerAddress::parse("davs://cloud.example.com/remote.php/dav/files/a").unwrap();
        assert_eq!(a.unc().unwrap(), r"\\cloud.example.com@SSL\remote.php\dav\files\a");
        let b = ServerAddress::parse("dav://host:8080").unwrap();
        assert_eq!((b.port, b.unc().unwrap()), (Some(8080), r"\\host@8080\DavWWWRoot".to_owned()));
        let c = ServerAddress::parse("https://host:8443/x").unwrap();
        assert_eq!((c.scheme, c.unc().unwrap()), (Scheme::Davs, r"\\host@SSL@8443\x".to_owned()));
        assert_eq!(c.uri(), "davs://host:8443/x");
    }

    #[test]
    fn sftp_and_errors() {
        let a = ServerAddress::parse("sftp://bob@srv:2222/home/bob").unwrap();
        assert_eq!((a.port, a.user.as_deref(), a.unc()), (Some(2222), Some("bob"), None));
        assert_eq!(a.uri(), "sftp://bob@srv:2222/home/bob");
        assert_eq!(ServerAddress::parse("srv/share"), Err(NEEDS_SCHEME));
        assert_eq!(ServerAddress::parse("gopher://x"), Err(UNKNOWN_SCHEME));
        assert_eq!(ServerAddress::parse("ftp://"), Err(NEEDS_HOST));
        let r = ServerAddress::parse("sftp://bob@Srv:2222/home/bob").unwrap().remote("").unwrap();
        assert_eq!(r.to_path(), std::path::PathBuf::from("sftp://bob@srv:2222/home/bob"));
        let r = ServerAddress::parse("ftps://h").unwrap().remote("eve").unwrap();
        assert_eq!((r.server.user.as_str(), r.path.as_str()), ("eve", "/"));
        assert!(ServerAddress::parse("smb://nas/x").unwrap().remote("").is_none());
    }
}
