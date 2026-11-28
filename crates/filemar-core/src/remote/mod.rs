//! Remote folders (SFTP, FTP, FTPS) as virtual folders: their paths ([`url`]) and what filemar needs from a server
//! ([`RemoteFs`]). The protocols themselves live in the `filemar-remote` crate, which hands out one shared
//! connection per server ([`RemoteHub`]); copying, moving and deleting between local and remote folders runs on
//! the file operations' engine, which sees a server as a [`vfs::RemoteVfs`]. Paths on the server are absolute and
//! `/` separated (`RemotePath::path`).

pub mod items;
pub mod ssh_config;
pub mod vfs;

pub use crate::place::{Protocol, RemotePath, Server, is_remote};

use crate::listing::ItemMeta;
use std::io::{self, Read, Write};
use std::sync::Arc;

/// What a server says about one item beyond [`ItemMeta`] (Properties).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteMeta {
    pub meta: ItemMeta,
    /// Unix permission bits (`0o755`), where the server reports them.
    pub mode: Option<u32>,
    /// Owner and group, by name where the server reports names, else by number.
    pub owner: Option<String>,
    pub group: Option<String>,
}

impl RemoteMeta {
    pub fn is_dir(&self) -> bool {
        self.meta.attrs & crate::listing::ATTR_DIRECTORY != 0
    }
}

/// Whether a name a server listed can be used as one path part: not empty, `.` or `..`, and without `/`, `\` or NUL.
/// A hostile server could otherwise send `../../.bashrc` and a download would write outside its target; a `\` would
/// be read as a separator on Windows.
pub fn is_plain_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.contains(['/', '\\', '\0'])
}

/// Why an address without a server name (`sftp:///x`) cannot be used (message id).
pub(crate) const NEEDS_HOST: &str = crate::tr_mark!("connect.address_needs_server");

/// The error for a server address without a server name (`sftp:///x`), which does not parse: translated, not the
/// system's English text for "invalid input".
pub fn bad_address() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, crate::i18n::t(NEEDS_HOST))
}

/// A file being written to a server. Dropping it without [`RemoteWriter::finish`] leaves an incomplete file,
/// which the caller removes.
pub trait RemoteWriter: Write + Send {
    /// Completes the upload (FTP: the server's confirmation).
    fn finish(self: Box<Self>) -> io::Result<()>;
}

/// One server, connected. Every call blocks (workers only) and may fail with the connection lost; the hub then
/// connects again on the next use.
pub trait RemoteFs: Send + Sync {
    /// The folder the login starts in (SFTP: the home folder; FTP: the working folder after login).
    fn home(&self) -> io::Result<String>;

    /// Lists the folder `dir` (without `.` and `..`); `control` is asked between entries, and a cancel ends the
    /// listing with [`Cancelled`](crate::control::Cancelled) (what `visit` got is partial).
    fn list(
        &self,
        dir: &str,
        visit: &mut dyn FnMut(&str, ItemMeta),
        control: &crate::control::Control,
    ) -> io::Result<()>;

    /// What `path` is: links are followed but keep [`crate::listing::ATTR_LINK`] (a broken one describes itself);
    /// `ErrorKind::NotFound` when it does not exist.
    fn stat(&self, path: &str) -> io::Result<RemoteMeta>;

    /// Reads the file `path` from the start.
    fn open_read(&self, path: &str) -> io::Result<Box<dyn Read + Send>>;

    /// Creates (or truncates) the file `path` for writing.
    fn create(&self, path: &str) -> io::Result<Box<dyn RemoteWriter>>;

    fn make_dir(&self, path: &str) -> io::Result<()>;

    /// Renames within the server; fails when `to` exists (servers differ there, callers check first).
    fn rename(&self, from: &str, to: &str) -> io::Result<()>;

    fn remove_file(&self, path: &str) -> io::Result<()>;

    /// Removes the empty folder `path`.
    fn remove_dir(&self, path: &str) -> io::Result<()>;

    /// Sets the modification time (seconds since 1970). Best effort: servers without it ignore it.
    fn set_modified(&self, _path: &str, _secs: i64) -> io::Result<()> {
        Ok(())
    }

    /// Sets the Unix permission bits. Best effort.
    fn set_mode(&self, _path: &str, _mode: u32) -> io::Result<()> {
        Ok(())
    }
}

/// Hands out the connection of a server (connected on first use, shared by every tab and job).
pub trait RemoteHub: Send + Sync {
    fn connect(&self, server: &Server) -> io::Result<Arc<dyn RemoteFs>>;
}

/// Seconds since 1970 of a server time, 0 when unknown (the listing's convention).
pub fn secs(t: Option<u64>) -> i64 {
    t.map_or(0, |t| t.min(i64::MAX as u64) as i64)
}
