//! This computer's file system: each method is the `std` call copying, moving and deleting use; the fast paths
//! (file identity, the platform's copy, links, folder metadata, unlock) are its [`Files`].
//! The file system interface of an operation ([`Vfs`], [`VfsWriter`]) lives here with it, since it names its local
//! implementation.

use super::entry::{Entry, EntryKind};
use crate::control::{Cancelled, Control};
use crate::paths::PathCase;
use crate::vfs::{FileIdentity, Files, remove_entry};
use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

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

pub struct LocalFs {
    files: Arc<dyn Files>,
    case: PathCase,
}

impl LocalFs {
    pub fn new(files: Arc<dyn Files>, case: PathCase) -> LocalFs {
        LocalFs { files, case }
    }

    pub fn files(&self) -> &dyn Files {
        &*self.files
    }

    pub fn case(&self) -> PathCase {
        self.case
    }

    /// The identity of what `path` leads to (links followed).
    pub fn identity(&self, path: &Path) -> Option<FileIdentity> {
        self.files.identity(path)
    }

    /// The identities of the folders from where `folder` really is (not a link that leads there) up to the root.
    pub fn ancestor_ids(&self, folder: &Path) -> Vec<FileIdentity> {
        let real = fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
        real.ancestors().filter_map(|a| self.files.identity(a)).collect()
    }
}

impl Vfs for LocalFs {
    fn list(&self, dir: &Path, visit: &mut dyn FnMut(&Path, io::Result<Entry>), control: &Control) -> io::Result<()> {
        for entry in fs::read_dir(dir)?.filter_map(Result::ok) {
            if control.is_cancelled() {
                return Err(Cancelled.into());
            }
            let path = entry.path();
            visit(&path, path.symlink_metadata().map(Entry::local));
        }
        Ok(())
    }

    fn list_paths(
        &self,
        dir: &Path,
        visit: &mut dyn FnMut(PathBuf, Option<EntryKind>),
        control: &Control,
    ) -> io::Result<()> {
        for entry in fs::read_dir(dir)?.filter_map(Result::ok) {
            if control.is_cancelled() {
                return Err(Cancelled.into());
            }
            visit(entry.path(), None);
        }
        Ok(())
    }

    fn stat(&self, path: &Path) -> io::Result<Option<Entry>> {
        match path.symlink_metadata() {
            Ok(meta) => Ok(Some(Entry::local(meta))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn open_read(&self, path: &Path) -> io::Result<Box<dyn Read + Send>> {
        Ok(Box::new(File::open(path)?))
    }

    fn create(&self, path: &Path) -> io::Result<Box<dyn VfsWriter>> {
        let file = OpenOptions::new().write(true).create_new(true).open(path)?;
        Ok(Box::new(LocalWriter { file: Some(file), path: path.to_path_buf() }))
    }

    fn make_dir(&self, path: &Path) -> io::Result<()> {
        fs::create_dir(path)
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        fs::rename(from, to)
    }

    fn replace(&self, from: &Path, to: &Path) -> io::Result<()> {
        fs::rename(from, to)
    }

    fn remove(&self, path: &Path, kind: EntryKind) -> io::Result<()> {
        match kind {
            EntryKind::Dir => fs::remove_dir(path),
            // A link to a folder is a directory entry on Windows and a file on Linux.
            EntryKind::Link => remove_entry(path),
            EntryKind::File | EntryKind::Special => fs::remove_file(path),
        }
    }

    fn set_modified(&self, path: &Path, secs: i64) {
        if secs > 0 {
            let _ = filetime::set_file_mtime(path, filetime::FileTime::from_unix_time(secs, 0));
        }
    }

    fn join(&self, dir: &Path, name: &OsStr) -> PathBuf {
        dir.join(name)
    }

    fn parent<'p>(&self, path: &'p Path) -> Option<&'p Path> {
        path.parent()
    }

    fn same_path(&self, a: &Path, b: &Path) -> bool {
        self.case.same_path(a, b)
    }

    fn is_under(&self, path: &Path, folder: &Path) -> bool {
        self.case.is_under(path, folder)
    }

    fn link_to_dir(&self, path: &Path, _entry: &Entry) -> bool {
        fs::metadata(path).is_ok_and(|m| m.is_dir())
    }

    fn local(&self) -> Option<&LocalFs> {
        Some(self)
    }
}

/// A new local file; removed unless finished.
struct LocalWriter {
    file: Option<File>,
    path: PathBuf,
}

impl Write for LocalWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.file.as_mut().ok_or(io::ErrorKind::BrokenPipe)?.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.as_mut().ok_or(io::ErrorKind::BrokenPipe)?.flush()
    }
}

impl VfsWriter for LocalWriter {
    fn finish(mut self: Box<Self>) -> io::Result<()> {
        let flushed = self.flush();
        if flushed.is_ok() {
            self.file = None;
        }
        flushed
    }

    fn abort(self: Box<Self>) {}
}

impl Drop for LocalWriter {
    fn drop(&mut self) {
        if self.file.take().is_some() {
            let _ = fs::remove_file(&self.path);
        }
    }
}
