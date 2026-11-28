//! This computer's file system: each method is the `std` call copying, moving and deleting use; the fast paths
//! (file identity, the platform's copy, links, folder metadata, unlock) are its [`Files`].

use super::{Entry, EntryKind, Vfs, VfsWriter};
use crate::control::{Cancelled, Control};
use crate::file_ops::{FileIdentity, Files, remove_entry};
use crate::paths::PathCase;
use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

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
