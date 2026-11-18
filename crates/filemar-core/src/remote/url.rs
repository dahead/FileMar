//! Paths of remote folders: `sftp://user@host:port/path`, `ftp://…`, `ftps://…` (explicit TLS). They travel through
//! filemar as ordinary `PathBuf`s (tabs, history, favorites, session), so joining a name with the platform's
//! separator must keep them valid: [`RemotePath::parse`] reads `\` as `/` where `\` is the separator (Windows). The
//! path on the server is absolute (`/` is the server's root); an address without a path is the root.

use std::path::{MAIN_SEPARATOR, Path, PathBuf};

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

    pub fn default_port(self) -> u16 {
        match self {
            Protocol::Sftp => 22,
            Protocol::Ftp | Protocol::Ftps => 21,
        }
    }

    /// The protocol of a scheme name (any case; also `ssh`, `scp` and `ftpes`). No allocation.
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

/// One server login: protocol, user (empty: the default, for SFTP from `~/.ssh/config` or the local user name),
/// host (or a `Host` alias of `~/.ssh/config`) and port (`None`: the default or the one `~/.ssh/config` names).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Server {
    pub protocol: Protocol,
    pub user: String,
    pub host: String,
    pub port: Option<u16>,
}

impl Server {
    /// `sftp://user@host:port` (user and port only when given), the start of every path on this server. Host names
    /// are lowercase, so one server has one key.
    pub fn key(&self) -> String {
        let mut s = String::with_capacity(16 + self.user.len() + self.host.len());
        s.push_str(self.protocol.name());
        s.push_str("://");
        if !self.user.is_empty() {
            s.push_str(&self.user);
            s.push('@');
        }
        s.push_str(&self.host);
        if let Some(port) = self.port {
            s.push(':');
            s.push_str(&port.to_string());
        }
        s
    }

    /// The port to connect to when nothing else names one.
    pub fn port_or_default(&self) -> u16 {
        self.port.unwrap_or(self.protocol.default_port())
    }
}

/// A folder or file on a server.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RemotePath {
    pub server: Server,
    /// Absolute on the server, `/` separated, without a trailing `/` (except the root `/`).
    pub path: String,
}

/// Whether `path` is a remote path (by its scheme; no allocation).
pub fn is_remote(path: &Path) -> bool {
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
        if host.is_empty() || host.contains(['[', ']', ' ']) {
            return None;
        }
        let server = Server { protocol, user: user.to_owned(), host: host.to_ascii_lowercase(), port };
        Some(RemotePath { server, path: normalize(path) })
    }

    /// The path as filemar keeps it (`sftp://user@host/home/user`).
    pub fn to_path(&self) -> PathBuf {
        let mut s = self.server.key();
        s.push_str(&self.path);
        PathBuf::from(s)
    }

    pub fn is_root(&self) -> bool {
        self.path == "/"
    }

    /// The item `name` in this folder.
    pub fn join(&self, name: &str) -> RemotePath {
        let mut path = String::with_capacity(self.path.len() + 1 + name.len());
        path.push_str(&self.path);
        if !self.is_root() {
            path.push('/');
        }
        path.push_str(name.trim_matches('/'));
        RemotePath { server: self.server.clone(), path }
    }

    /// The folder this item is in; `None` for the root.
    pub fn parent(&self) -> Option<RemotePath> {
        if self.is_root() {
            return None;
        }
        let cut = self.path.rfind('/').unwrap_or(0);
        let path = if cut == 0 { "/".to_owned() } else { self.path[..cut].to_owned() };
        Some(RemotePath { server: self.server.clone(), path })
    }

    /// The last part of the path (the host for the root).
    pub fn name(&self) -> &str {
        if self.is_root() { &self.server.host } else { self.path.rsplit('/').next().unwrap_or_default() }
    }
}

/// `/a//b/./c/` → `/a/b/c`; `..` steps up (never above the root).
fn normalize(path: &str) -> String {
    let mut out = String::with_capacity(path.len() + 1);
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => out.truncate(out.rfind('/').unwrap_or(0)),
            part => {
                out.push('/');
                out.push_str(part);
            }
        }
    }
    if out.is_empty() {
        out.push('/');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> RemotePath {
        RemotePath::parse_str(s).unwrap()
    }

    #[test]
    fn full_addresses_are_parsed_and_written_back() {
        let p = parse("sftp://bob@Srv.example.com:2222/home/bob/");
        assert_eq!(
            p.server,
            Server { protocol: Protocol::Sftp, user: "bob".into(), host: "srv.example.com".into(), port: Some(2222) }
        );
        assert_eq!(p.path, "/home/bob");
        assert_eq!(p.to_path(), PathBuf::from("sftp://bob@srv.example.com:2222/home/bob"));
        assert_eq!(p.server.port_or_default(), 2222);
    }

    #[test]
    fn short_addresses_mean_the_root() {
        let p = parse("ftp://host");
        assert_eq!((p.server.user.as_str(), p.server.port, p.path.as_str()), ("", None, "/"));
        assert!(p.is_root());
        assert_eq!(p.name(), "host");
        assert_eq!(p.parent(), None);
        assert_eq!(parse("ssh://h/x").server.protocol, Protocol::Sftp);
        assert_eq!(parse("FTPES://h").server.protocol, Protocol::Ftps);
    }

    #[test]
    fn join_and_parent_walk_the_tree() {
        let root = parse("sftp://h");
        let docs = root.join("docs");
        assert_eq!(docs.path, "/docs");
        let file = docs.join("a b.txt");
        assert_eq!(file.to_path(), PathBuf::from("sftp://h/docs/a b.txt"));
        assert_eq!(file.name(), "a b.txt");
        assert_eq!(file.parent(), Some(docs.clone()));
        assert_eq!(docs.parent(), Some(root));
    }

    #[test]
    fn paths_joined_by_the_platform_stay_remote() {
        let joined = Path::new("sftp://h/docs").join("x");
        assert!(is_remote(&joined));
        assert_eq!(RemotePath::parse(&joined).unwrap().path, "/docs/x");
        assert_eq!(parse("sftp://h/a/./b/../c//").path, "/a/c");
        assert_eq!(parse("sftp://h/../..").path, "/");
    }

    #[test]
    fn other_paths_are_not_remote() {
        for s in ["/home/x", r"C:\x", "smb://nas/share", "::Trash", "sftp:/x", "http://h"] {
            assert!(!is_remote(Path::new(s)), "{s}");
        }
        assert!(RemotePath::parse_str("sftp://").is_none());
        assert!(RemotePath::parse_str("sftp://u@/x").is_none());
        assert!(RemotePath::parse_str("ftp://h:99999").is_none());
        assert!(is_remote(Path::new("FTP://h")));
    }
}
