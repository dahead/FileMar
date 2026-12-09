//! The servers' file system as core sees it: the ports the remote crate implements and their values.

use super::address::AddressError;
use super::connect::ConnectError;
use crate::listing::{ItemMeta, Owner, UnixMode};
use crate::path::{FileName, Server, ServerPath};
use crate::time::Timestamp;
use crate::vfs::temp_name;
use std::io::{self, Read, Write};
use std::sync::Arc;

/// What a server says about one item beyond [`ItemMeta`] (Properties).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteMeta {
    pub meta: ItemMeta,
    /// Unix permission bits, where the server reports them.
    pub mode: Option<UnixMode>,
    /// Owner and group, by name where the server reports names, else by number.
    pub owner: Option<Owner>,
    pub group: Option<Owner>,
}

impl RemoteMeta {
    pub fn is_dir(&self) -> bool {
        self.meta.kind.is_folder()
    }
}

/// The error for a server address without a server name (`sftp:///x`), which does not parse: translated, not the
/// system's English text for "invalid input".
pub fn bad_address() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, AddressError::NeedsHost)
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
    fn home(&self) -> io::Result<ServerPath>;

    /// Lists the folder `dir`; `control` is asked between entries, and a cancel ends the listing with
    /// [`Cancelled`](crate::control::Cancelled) (what `visit` got is partial). Names that are no plain [`FileName`]
    /// (`.`, `..`, a name with a `/`) are left out.
    fn list(
        &self,
        dir: &ServerPath,
        visit: &mut dyn FnMut(&FileName, ItemMeta),
        control: &crate::control::Control,
    ) -> io::Result<()>;

    /// What `path` is: links are followed but stay a [`crate::listing::ItemKind::Link`] (a broken one describes itself);
    /// `ErrorKind::NotFound` when it does not exist.
    fn stat(&self, path: &ServerPath) -> io::Result<RemoteMeta>;

    /// Reads the file `path` from the start.
    fn open_read(&self, path: &ServerPath) -> io::Result<Box<dyn Read + Send>>;

    /// Creates (or truncates) the file `path` for writing.
    fn create(&self, path: &ServerPath) -> io::Result<Box<dyn RemoteWriter>>;

    fn make_dir(&self, path: &ServerPath) -> io::Result<()>;

    /// Renames within the server; fails when `to` exists (servers differ there, callers check first).
    fn rename(&self, from: &ServerPath, to: &ServerPath) -> io::Result<()>;

    /// Puts the file `from` in the place of the existing file or link `to`. A server that can do it in one step
    /// overrides this; the default is [`replace_by_renames`].
    fn replace(&self, from: &ServerPath, to: &ServerPath) -> io::Result<()> {
        replace_by_renames(self, from, to)
    }

    fn remove_file(&self, path: &ServerPath) -> io::Result<()>;

    /// Removes the empty folder `path`.
    fn remove_dir(&self, path: &ServerPath) -> io::Result<()>;

    /// Sets the modification time. Best effort: servers without it ignore it; a time the protocol cannot carry is
    /// an error.
    fn set_modified(&self, _path: &ServerPath, _time: Timestamp) -> io::Result<()> {
        Ok(())
    }

    /// Sets the Unix permission bits. Best effort.
    fn set_mode(&self, _path: &ServerPath, _mode: UnixMode) -> io::Result<()> {
        Ok(())
    }
}

/// Replaces `to` with `from` in three renames on a server that cannot do it in one step: `to` moves aside first and
/// only goes once `from` has its name; when that rename fails, `to` gets its name back, so the old file is never lost.
pub fn replace_by_renames<F: RemoteFs + ?Sized>(fs: &F, from: &ServerPath, to: &ServerPath) -> io::Result<()> {
    let aside = to
        .parent()
        .zip(FileName::new(&temp_name()))
        .map(|(folder, name)| folder.join(&name))
        .ok_or(io::ErrorKind::InvalidInput)?;
    fs.rename(to, &aside)?;
    if let Err(e) = fs.rename(from, to) {
        let _ = fs.rename(&aside, to);
        return Err(e);
    }
    // The new file is in place; an old one left under its hidden temporary name is only clutter.
    let _ = fs.remove_file(&aside);
    Ok(())
}

/// Hands out the connection of a server (connected on first use, shared by every tab and job).
pub trait RemoteHub: Send + Sync {
    fn connect(&self, server: &Server) -> Result<Arc<dyn RemoteFs>, ConnectError>;
}

#[cfg(test)]
mod tests;
