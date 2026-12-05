//! A server as filemar names it: scheme, user, host and port ([`Server`]). One model for every server: `S` is the
//! kind of scheme, [`Protocol`] for the servers filemar speaks itself (SFTP, FTP, FTPS) and [`Scheme`] for any
//! address "Connect to server" takes (also SMB and WebDAV, which the system connects). Its text form
//! (`sftp://user@host:port`) is written only by `Display`.

use std::fmt;
use std::hash::Hash;

/// A protocol filemar speaks itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Protocol {
    Sftp,
    Ftp,
    /// FTP with explicit TLS (`AUTH TLS` on the FTP port).
    Ftps,
}

impl Protocol {
    pub const ALL: [Protocol; 3] = [Protocol::Sftp, Protocol::Ftp, Protocol::Ftps];

    pub fn name(self) -> &'static str {
        match self {
            Protocol::Sftp => "sftp",
            Protocol::Ftp => "ftp",
            Protocol::Ftps => "ftps",
        }
    }

    pub(crate) fn default_port(self) -> u16 {
        match self {
            Protocol::Sftp => 22,
            Protocol::Ftp | Protocol::Ftps => 21,
        }
    }

    /// The protocol of a scheme name in a server folder's address (any case; also `ssh`, `scp` and `ftpes`). No
    /// allocation.
    pub fn from_name(name: &str) -> Option<Protocol> {
        const NAMES: [(&str, Protocol); 6] = [
            ("sftp", Protocol::Sftp),
            ("ssh", Protocol::Sftp),
            ("scp", Protocol::Sftp),
            ("ftp", Protocol::Ftp),
            ("ftps", Protocol::Ftps),
            ("ftpes", Protocol::Ftps),
        ];
        NAMES.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|&(_, p)| p)
    }
}

/// Any scheme "Connect to server" takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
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

    /// The scheme of a typed scheme name (any case; also `cifs`, `webdav(s)`, `http(s)`, `ssh` and `ftpes`).
    pub(crate) fn parse(name: &str) -> Option<Scheme> {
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

    /// Every scheme, in the order a list of them shows.
    pub const ALL: [Scheme; 6] = [Scheme::Smb, Scheme::Dav, Scheme::Davs, Scheme::Sftp, Scheme::Ftp, Scheme::Ftps];

    /// Who connects this scheme's servers: filemar itself (with the protocol it speaks) or the system.
    pub fn connector(self) -> Connector {
        match self {
            Scheme::Sftp => Connector::Filemar(Protocol::Sftp),
            Scheme::Ftp => Connector::Filemar(Protocol::Ftp),
            Scheme::Ftps => Connector::Filemar(Protocol::Ftps),
            Scheme::Smb | Scheme::Dav | Scheme::Davs => Connector::System,
        }
    }

    /// The protocol filemar speaks for this scheme; `None` for the schemes the system connects.
    pub fn protocol(self) -> Option<Protocol> {
        match self.connector() {
            Connector::Filemar(protocol) => Some(protocol),
            Connector::System => None,
        }
    }

    /// The protocol's name as the user reads it (`SMB`, `WebDAV`): the same for both WebDAV schemes.
    pub fn protocol_name(self) -> &'static str {
        match self {
            Scheme::Smb => "SMB",
            Scheme::Dav | Scheme::Davs => "WebDAV",
            Scheme::Sftp => "SFTP",
            Scheme::Ftp => "FTP",
            Scheme::Ftps => "FTPS",
        }
    }
}

/// Who connects a server of a [`Scheme`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connector {
    /// filemar's own connection, in this protocol.
    Filemar(Protocol),
    /// The system (SMB, WebDAV): the share becomes a folder on this computer.
    System,
}

impl From<Protocol> for Scheme {
    fn from(protocol: Protocol) -> Scheme {
        match protocol {
            Protocol::Sftp => Scheme::Sftp,
            Protocol::Ftp => Scheme::Ftp,
            Protocol::Ftps => Scheme::Ftps,
        }
    }
}

/// The kinds of scheme a [`Server`] can have.
pub trait ServerScheme: Copy + fmt::Debug + Eq + Hash {
    /// The scheme as a server's text form starts (`sftp`).
    fn name(self) -> &'static str;
}

impl ServerScheme for Protocol {
    fn name(self) -> &'static str {
        Protocol::name(self)
    }
}

impl ServerScheme for Scheme {
    fn name(self) -> &'static str {
        Scheme::name(self)
    }
}

/// The user a login names; a server without one logs in as the default user (for SFTP the one of `~/.ssh/config`
/// or the local user name, for FTP anonymously).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct UserName(Box<str>);

impl UserName {
    /// `None` for an empty name.
    pub fn new(name: &str) -> Option<UserName> {
        (!name.is_empty()).then(|| UserName(name.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for UserName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A server's host name, address or `~/.ssh/config` alias, in lowercase (ASCII), so one server has one name.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct HostName(Box<str>);

impl HostName {
    /// `None` for an empty name.
    pub fn new(name: &str) -> Option<HostName> {
        (!name.is_empty()).then(|| HostName(name.to_ascii_lowercase().into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for HostName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// One server login: scheme, user (`None`: the default), host and port (`None`: the scheme's default, or for SFTP
/// the one `~/.ssh/config` names). It is its own key: two equal values are one connection.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Server<S = Protocol> {
    pub scheme: S,
    pub user: Option<UserName>,
    pub host: HostName,
    pub port: Option<u16>,
}

impl Server {
    /// The port to connect to when nothing else names one.
    pub fn port_or_default(&self) -> u16 {
        self.port.unwrap_or(self.scheme.default_port())
    }
}

impl<S: ServerScheme> fmt::Display for Server<S> {
    /// `sftp://user@host:port` (user and port only when given), the start of every path on this server.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}://", self.scheme.name())?;
        if let Some(user) = &self.user {
            write!(f, "{user}@")?;
        }
        f.write_str(self.host.as_str())?;
        if let Some(port) = self.port {
            write!(f, ":{port}")?;
        }
        Ok(())
    }
}
