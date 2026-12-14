//! What copying, moving and deleting need of a file system ([`Vfs`]): its own kind of path ([`VfsPath`]), so a path
//! of one file system never reaches another, and a new file being written ([`VfsWriter`]).

use super::entry::{Entry, EntryKind};
use crate::control::Control;
use crate::path::{FileName, ItemPath, LocalPath, ServerPath};
use crate::time::Timestamp;
use std::ffi::OsStr;
use std::fmt;
use std::io::{self, Read, Write};
use std::path::{Component, Path};

/// A path of one file system. Names travel from one file system to another as `OsStr`.
pub trait VfsPath: Clone + fmt::Debug + Send + Sync {
    /// The item `name` in this folder; `InvalidInput` when this file system cannot name an item so (a name with a
    /// separator, a drive or `..`, which would lead out of the folder).
    fn child(&self, name: &OsStr) -> io::Result<Self>;

    /// The folder this item lies in; `None` at a root.
    fn folder(&self) -> Option<Self>;

    /// The item's name; `None` at a root.
    fn leaf(&self) -> Option<&OsStr>;
}

/// The error for a name a file system cannot hold.
fn invalid_name() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, filemar_i18n::t("rename.invalid_characters"))
}

impl VfsPath for LocalPath {
    fn child(&self, name: &OsStr) -> io::Result<LocalPath> {
        let mut parts = Path::new(name).components();
        match (parts.next(), parts.next()) {
            (Some(Component::Normal(_)), None) => Ok(self.join(name)),
            _ => Err(invalid_name()),
        }
    }

    fn folder(&self) -> Option<LocalPath> {
        LocalPath::folder(self)
    }

    fn leaf(&self) -> Option<&OsStr> {
        self.file_name()
    }
}

impl VfsPath for ServerPath {
    fn child(&self, name: &OsStr) -> io::Result<ServerPath> {
        // A name this computer cannot spell in Unicode goes up as it reads (with replacement characters).
        FileName::new(&name.to_string_lossy()).map(|name| self.join(&name)).ok_or_else(invalid_name)
    }

    fn folder(&self) -> Option<ServerPath> {
        self.parent()
    }

    fn leaf(&self) -> Option<&OsStr> {
        self.name().map(OsStr::new)
    }
}

/// A new file being written. Every writer ends with exactly one [`VfsWriter::finish`] or [`VfsWriter::abort`]; one
/// dropped without either (only while a panic unwinds) may leave its partial file behind.
pub trait VfsWriter: Write + Send {
    /// Completes the file; when that fails, the partial file is removed.
    fn finish(self: Box<Self>) -> io::Result<()>;
    /// Removes the partial file.
    fn abort(self: Box<Self>);
}

/// How often an operation reads each folder of a file system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderReads {
    Once,
    /// Once to count, once to work: the first listing is kept for the second read.
    Twice,
}

/// A file system. Every call may block (workers only). Links are never followed, except where a method says so.
pub trait Vfs: Send + Sync {
    type Path: VfsPath;

    /// Calls `visit` with the path and what it is for each item of the folder `dir`; an item that cannot be read
    /// comes as an error at `dir` (its name is unknown). Ends with [`Cancelled`](crate::control::Cancelled) once
    /// `control` is cancelled. No lock is held while `visit` runs, so it may list other folders.
    fn list(
        &self,
        dir: &Self::Path,
        visit: &mut dyn FnMut(&Self::Path, io::Result<Entry>),
        control: &Control,
    ) -> io::Result<()>;

    /// [`Vfs::list`] for a walk that looks at each item later: the path and what the item is where the listing says
    /// it anyway (a server), `None` where that would take a call per item (this computer). Items that cannot be read
    /// may be left out: a walk that removes them then fails at their folder, which says so.
    fn list_paths(
        &self,
        dir: &Self::Path,
        visit: &mut dyn FnMut(Self::Path, Option<EntryKind>),
        control: &Control,
    ) -> io::Result<()> {
        self.list(
            dir,
            &mut |path, entry| {
                if let Ok(entry) = entry {
                    visit(path.clone(), Some(entry.kind()));
                }
            },
            control,
        )
    }

    /// What `path` is (a link itself). `Ok(None)` when there is nothing to work with: it is missing, or (this
    /// computer) it cannot be looked at, which the work on it then reports. `Err` is a failure to report (a
    /// server's connection).
    fn stat(&self, path: &Self::Path) -> io::Result<Option<Entry>>;

    fn open_read(&self, path: &Self::Path) -> io::Result<Box<dyn Read + Send>>;

    /// A new file at `path`.
    fn create(&self, path: &Self::Path) -> io::Result<Box<dyn VfsWriter>>;

    fn make_dir(&self, path: &Self::Path) -> io::Result<()>;

    /// Renames `from` to the missing `to`; `ErrorKind::CrossesDevices`: copy and delete instead.
    fn rename(&self, from: &Self::Path, to: &Self::Path) -> io::Result<()>;

    /// Puts the file `from` in the place of the existing file or link `to`. Never removes `to` before `from` has
    /// its name: when it fails, the old file is still there.
    fn replace(&self, from: &Self::Path, to: &Self::Path) -> io::Result<()>;

    /// Removes a file, a link (as a link) or an empty folder.
    fn remove(&self, path: &Self::Path, kind: EntryKind) -> io::Result<()>;

    /// Removes what a move copied from `path`, which was `seen` then. This computer looks at the item again
    /// (missing: nothing to do) and takes a read-only flag out of the way; a server removes it as it was seen.
    fn remove_copied(&self, path: &Self::Path, seen: EntryKind) -> io::Result<()>;

    /// Before any item a move copied is removed: takes a read-only flag off the copied folder `path`, so the items
    /// in it can go before it does (a folder without write permission on Linux). Nothing on a server.
    fn unlock_copied_folder(&self, _path: &Self::Path) {}

    /// Sets the modification time. Best effort.
    fn set_modified(&self, path: &Self::Path, time: Timestamp);

    fn same_path(&self, a: &Self::Path, b: &Self::Path) -> bool;

    /// `path` is `folder` or lies below it.
    fn is_under(&self, path: &Self::Path, folder: &Self::Path) -> bool;

    /// The link `path` (`entry`) leads to a folder.
    fn link_to_dir(&self, path: &Self::Path, entry: &Entry) -> bool;

    /// The existing item `path` (`entry`) takes the content of a folder that goes onto it: a folder, and on a
    /// server also a link to one (the server follows it).
    fn takes_folder(&self, path: &Self::Path, entry: &Entry) -> bool;

    /// Makes the item `path` (`entry`) deletable and replaceable when a read-only flag stands in the way, without
    /// opening it to other users. Nothing where no such flag exists. Best effort.
    fn unlock(&self, _path: &Self::Path, _entry: &Entry) {}

    /// How often the operation reads each folder: [`FolderReads::Twice`] keeps the count's listings for the work.
    fn folder_reads(&self) -> FolderReads;

    /// The path as the operation's outcome, errors and progress name it.
    fn item_path(&self, path: &Self::Path) -> ItemPath;
}
