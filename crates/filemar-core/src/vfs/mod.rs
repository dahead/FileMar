//! One file system interface for copying, moving and deleting: this computer ([`LocalFs`]) and a server
//! ([`RemoteVfs`](crate::remote::vfs::RemoteVfs)). Paths are `&Path` in filemar's own text form, read by the file
//! system they belong to: a local path byte for byte, a server path as `sftp://user@host:port/a/b`. [`Sides`] picks
//! the file system of a path. Links are never followed, except where a method says so.

mod copy;
mod files;
mod local;
mod resolve;

pub use copy::{Tick, copy_data};
pub(crate) use copy::{remove_entry, temp_name, temp_sibling};
pub use files::{FileIdentity, Files};
pub use local::LocalFs;
pub use resolve::Sides;

use crate::control::Control;
use crate::dir_reader::meta_from_std;
use crate::listing::{ATTR_DIRECTORY, ATTR_LINK, ItemMeta};
use std::ffi::OsStr;
use std::fs::Metadata;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// What an item is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Dir,
    /// A symbolic link or junction, also to a folder.
    Link,
    /// A pipe, socket or device.
    Special,
}

/// What a file system says about one item (of the item itself, not of a link's target).
#[derive(Clone, Debug)]
pub struct Entry(Repr);

#[derive(Clone, Debug)]
enum Repr {
    Local(Metadata),
    Remote(ItemMeta),
}

impl Entry {
    pub fn local(meta: Metadata) -> Entry {
        Entry(Repr::Local(meta))
    }

    pub fn remote(meta: ItemMeta) -> Entry {
        Entry(Repr::Remote(meta))
    }

    pub fn kind(&self) -> EntryKind {
        match &self.0 {
            Repr::Local(m) if m.file_type().is_symlink() => EntryKind::Link,
            Repr::Local(m) if m.is_dir() => EntryKind::Dir,
            Repr::Local(m) if m.is_file() => EntryKind::File,
            Repr::Local(_) => EntryKind::Special,
            Repr::Remote(m) if m.attrs & ATTR_LINK != 0 => EntryKind::Link,
            Repr::Remote(m) if m.attrs & ATTR_DIRECTORY != 0 => EntryKind::Dir,
            Repr::Remote(_) => EntryKind::File,
        }
    }

    /// A folder to walk into (not a link to one).
    pub fn is_dir(&self) -> bool {
        self.kind() == EntryKind::Dir
    }

    /// Bytes (the length the file system reports, also for folders and links).
    pub fn size(&self) -> u64 {
        match &self.0 {
            Repr::Local(m) => m.len(),
            Repr::Remote(m) => m.size,
        }
    }

    /// Last modified, seconds since 1970 (0: unknown).
    pub fn modified(&self) -> i64 {
        match &self.0 {
            Repr::Local(m) => m.modified().map_or(0, crate::dir_reader::unix_secs),
            Repr::Remote(m) => m.modified,
        }
    }

    /// As a list shows it (for a conflict).
    pub fn item_meta(&self) -> ItemMeta {
        match &self.0 {
            Repr::Local(m) => meta_from_std(m),
            Repr::Remote(m) => *m,
        }
    }

    /// The local metadata ([`Files`](crate::vfs::Files) takes it); `None` on a server.
    pub fn std(&self) -> Option<&Metadata> {
        match &self.0 {
            Repr::Local(m) => Some(m),
            Repr::Remote(_) => None,
        }
    }
}

/// A new file being written. Dropped without [`VfsWriter::finish`], the partial file is removed.
pub trait VfsWriter: Write + Send {
    /// Completes the file; when that fails, the partial file is removed.
    fn finish(self: Box<Self>) -> io::Result<()>;
    /// Removes the partial file.
    fn abort(self: Box<Self>);
}

/// A file system. Every call may block (workers only).
pub trait Vfs: Send + Sync {
    /// Calls `visit` with the full path (valid during the call) and what it is for each item of the folder `dir`;
    /// links are not followed. Ends with [`Cancelled`](crate::control::Cancelled) once `control` is cancelled. No
    /// lock is held while `visit` runs, so it may list other folders.
    fn list(&self, dir: &Path, visit: &mut dyn FnMut(&Path, io::Result<Entry>), control: &Control) -> io::Result<()>;

    /// [`Vfs::list`] for a walk that looks at each item later: the full path and what the item is where the listing
    /// says it anyway (a server), `None` where that would take a call per item (this computer). Items that cannot
    /// be read may be left out.
    fn list_paths(
        &self,
        dir: &Path,
        visit: &mut dyn FnMut(PathBuf, Option<EntryKind>),
        control: &Control,
    ) -> io::Result<()> {
        self.list(
            dir,
            &mut |path, entry| {
                if let Ok(entry) = entry {
                    visit(path.to_path_buf(), Some(entry.kind()));
                }
            },
            control,
        )
    }

    /// What `path` is (a link itself); `Ok(None)` when it is missing.
    fn stat(&self, path: &Path) -> io::Result<Option<Entry>>;

    fn open_read(&self, path: &Path) -> io::Result<Box<dyn Read + Send>>;

    /// A new file at `path`.
    fn create(&self, path: &Path) -> io::Result<Box<dyn VfsWriter>>;

    fn make_dir(&self, path: &Path) -> io::Result<()>;

    /// Renames `from` to the missing `to` on this file system; `ErrorKind::CrossesDevices`: copy and delete
    /// instead.
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;

    /// Puts the file `from` in the place of the existing file or link `to`.
    fn replace(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.remove(to, EntryKind::File)?;
        self.rename(from, to)
    }

    /// Removes a file, a link (as a link) or an empty folder.
    fn remove(&self, path: &Path, kind: EntryKind) -> io::Result<()>;

    /// Sets the modification time (seconds since 1970; 0 or less: nothing). Best effort.
    fn set_modified(&self, path: &Path, secs: i64);

    /// The item `name` in the folder `dir`.
    fn join(&self, dir: &Path, name: &OsStr) -> PathBuf;

    /// The folder `path` is in; `None` at a root (also a server's).
    fn parent<'p>(&self, path: &'p Path) -> Option<&'p Path>;

    fn same_path(&self, a: &Path, b: &Path) -> bool;

    /// `path` is `folder` or lies below it.
    fn is_under(&self, path: &Path, folder: &Path) -> bool;

    /// The link `path` (`entry`) leads to a folder.
    fn link_to_dir(&self, path: &Path, entry: &Entry) -> bool;

    /// This computer's file system, with its own fast paths.
    fn local(&self) -> Option<&LocalFs> {
        None
    }
}

/// Both are one file system (one instance per file system and operation).
pub fn same_fs(a: &dyn Vfs, b: &dyn Vfs) -> bool {
    std::ptr::addr_eq(a as *const dyn Vfs, b as *const dyn Vfs)
}
