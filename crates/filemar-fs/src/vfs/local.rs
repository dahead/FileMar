//! This computer's file system as a [`Vfs`]: each method is the `std` call copying, moving and deleting use; the fast
//! paths (file identity, the platform's copy, links, folder metadata, unlock) are its [`Files`].

use super::entry::{Entry, EntryKind};
use super::port::{FolderReads, Vfs, VfsWriter};
use crate::control::{Cancelled, Control};
use crate::path::{ItemPath, LocalPath, PathCase};
use crate::time::Timestamp;
use crate::vfs::{FileIdentity, Files, remove_entry};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;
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
    type Path = LocalPath;

    fn list(
        &self,
        dir: &LocalPath,
        visit: &mut dyn FnMut(&LocalPath, io::Result<Entry>),
        control: &Control,
    ) -> io::Result<()> {
        for entry in fs::read_dir(dir)? {
            if control.is_cancelled() {
                return Err(Cancelled.into());
            }
            match entry {
                Ok(entry) => {
                    let path = dir.join(entry.file_name());
                    visit(&path, path.symlink_metadata().map(Entry::local));
                }
                Err(e) => visit(dir, Err(e)),
            }
        }
        Ok(())
    }

    fn list_paths(
        &self,
        dir: &LocalPath,
        visit: &mut dyn FnMut(LocalPath, Option<EntryKind>),
        control: &Control,
    ) -> io::Result<()> {
        for entry in fs::read_dir(dir)?.filter_map(Result::ok) {
            if control.is_cancelled() {
                return Err(Cancelled.into());
            }
            visit(dir.join(entry.file_name()), None);
        }
        Ok(())
    }

    fn stat(&self, path: &LocalPath) -> io::Result<Option<Entry>> {
        Ok(path.symlink_metadata().ok().map(Entry::local))
    }

    fn open_read(&self, path: &LocalPath) -> io::Result<Box<dyn Read + Send>> {
        Ok(Box::new(File::open(path)?))
    }

    fn create(&self, path: &LocalPath) -> io::Result<Box<dyn VfsWriter>> {
        let file = OpenOptions::new().write(true).create_new(true).open(path)?;
        Ok(Box::new(LocalWriter { file: Some(file), path: path.clone() }))
    }

    fn make_dir(&self, path: &LocalPath) -> io::Result<()> {
        fs::create_dir(path)
    }

    fn rename(&self, from: &LocalPath, to: &LocalPath) -> io::Result<()> {
        fs::rename(from, to)
    }

    fn replace(&self, from: &LocalPath, to: &LocalPath) -> io::Result<()> {
        fs::rename(from, to)
    }

    fn remove(&self, path: &LocalPath, kind: EntryKind) -> io::Result<()> {
        match kind {
            EntryKind::Dir => fs::remove_dir(path),
            // A link to a folder is a directory entry on Windows and a file on Linux.
            EntryKind::Link => remove_entry(path),
            EntryKind::File | EntryKind::Special => fs::remove_file(path),
        }
    }

    fn remove_copied(&self, path: &LocalPath, _seen: EntryKind) -> io::Result<()> {
        let Some(entry) = self.stat(path)? else { return Ok(()) };
        self.unlock(path, &entry);
        self.remove(path, entry.kind())
    }

    fn unlock_copied_folder(&self, path: &LocalPath) {
        if let Ok(Some(entry)) = self.stat(path)
            && entry.is_dir()
        {
            self.unlock(path, &entry);
        }
    }

    fn set_modified(&self, path: &LocalPath, time: Timestamp) {
        let _ = filetime::set_file_mtime(path, filetime::FileTime::from_unix_time(time.unix(), 0));
    }

    fn same_path(&self, a: &LocalPath, b: &LocalPath) -> bool {
        self.case.same_path(a, b)
    }

    fn is_under(&self, path: &LocalPath, folder: &LocalPath) -> bool {
        self.case.is_under(path, folder)
    }

    fn link_to_dir(&self, path: &LocalPath, _entry: &Entry) -> bool {
        fs::metadata(path).is_ok_and(|m| m.is_dir())
    }

    fn takes_folder(&self, _path: &LocalPath, entry: &Entry) -> bool {
        entry.is_dir()
    }

    fn unlock(&self, path: &LocalPath, entry: &Entry) {
        if let Some(meta) = entry.std() {
            self.files.unlock(path, meta);
        }
    }

    fn folder_reads(&self) -> FolderReads {
        FolderReads::Once
    }

    fn item_path(&self, path: &LocalPath) -> ItemPath {
        ItemPath::Local(path.clone())
    }
}

/// A new local file; removed unless finished (also when dropped: that is quick and stays on this computer).
struct LocalWriter {
    file: Option<File>,
    path: LocalPath,
}

impl LocalWriter {
    /// Closes and removes the partial file, once.
    fn discard(&mut self) {
        if self.file.take().is_some() {
            let _ = fs::remove_file(&self.path);
        }
    }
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
        match flushed {
            Ok(()) => self.file = None,
            Err(_) => self.discard(),
        }
        flushed
    }

    fn abort(mut self: Box<Self>) {
        self.discard();
    }
}

impl Drop for LocalWriter {
    fn drop(&mut self) {
        self.discard();
    }
}
