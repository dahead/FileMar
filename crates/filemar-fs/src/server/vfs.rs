//! A server as a [`Vfs`]: its paths are [`ServerPath`]s. With [`FolderReads::Twice`], each folder's listing is kept
//! from its first read to its second, so an operation that counts before it works lists every server folder once.

use super::port::{RemoteFs, RemoteWriter};
use crate::control::{Cancelled, Control};
use crate::listing::ItemMeta;
use crate::path::{FileName, ItemPath, RemotePath, Server, ServerPath};
use crate::time::Timestamp;
use crate::vfs::{Entry, EntryKind, FolderReads, Vfs, VfsWriter};
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::sync::{Arc, Mutex, PoisonError};

type Listing = Vec<(FileName, ItemMeta)>;

pub struct RemoteVfs {
    fs: Arc<dyn RemoteFs>,
    server: Server,
    reads: FolderReads,
    /// The listings read once and not yet read again ([`FolderReads::Twice`]).
    memo: Mutex<HashMap<ServerPath, Listing>>,
}

impl RemoteVfs {
    pub fn new(fs: Arc<dyn RemoteFs>, server: &Server, reads: FolderReads) -> RemoteVfs {
        RemoteVfs { fs, server: server.clone(), reads, memo: Mutex::default() }
    }

    pub fn fs(&self) -> &Arc<dyn RemoteFs> {
        &self.fs
    }

    pub fn server(&self) -> &Server {
        &self.server
    }

    /// The items of `dir`: kept from an earlier read (then forgotten), else from the server.
    fn listing(&self, dir: &ServerPath, control: &Control) -> io::Result<(Listing, bool)> {
        let kept = match self.reads {
            FolderReads::Once => None,
            FolderReads::Twice => self.memo.lock().unwrap_or_else(PoisonError::into_inner).remove(dir),
        };
        if let Some(kept) = kept {
            return Ok((kept, true));
        }
        let mut items = Vec::new();
        self.fs.list(dir, &mut |name, meta| items.push((name.clone(), meta)), control)?;
        Ok((items, false))
    }
}

impl Vfs for RemoteVfs {
    type Path = ServerPath;

    fn list(
        &self,
        dir: &ServerPath,
        visit: &mut dyn FnMut(&ServerPath, io::Result<Entry>),
        control: &Control,
    ) -> io::Result<()> {
        let (items, kept) = self.listing(dir, control)?;
        for (name, meta) in &items {
            if control.is_cancelled() {
                return Err(Cancelled.into());
            }
            visit(&dir.join(name), Ok(Entry::remote(*meta)));
        }
        match self.reads {
            FolderReads::Twice if !kept => {
                self.memo.lock().unwrap_or_else(PoisonError::into_inner).insert(dir.clone(), items);
            }
            FolderReads::Twice | FolderReads::Once => {}
        }
        Ok(())
    }

    fn stat(&self, path: &ServerPath) -> io::Result<Option<Entry>> {
        match self.fs.stat(path) {
            Ok(meta) => Ok(Some(Entry::remote(meta.meta))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn open_read(&self, path: &ServerPath) -> io::Result<Box<dyn Read + Send>> {
        self.fs.open_read(path)
    }

    fn create(&self, path: &ServerPath) -> io::Result<Box<dyn VfsWriter>> {
        let writer = self.fs.create(path)?;
        Ok(Box::new(Upload { writer: Some(writer), fs: self.fs.clone(), path: path.clone() }))
    }

    fn make_dir(&self, path: &ServerPath) -> io::Result<()> {
        self.fs.make_dir(path)
    }

    fn rename(&self, from: &ServerPath, to: &ServerPath) -> io::Result<()> {
        self.fs.rename(from, to)
    }

    fn replace(&self, from: &ServerPath, to: &ServerPath) -> io::Result<()> {
        self.fs.replace(from, to)
    }

    fn remove(&self, path: &ServerPath, kind: EntryKind) -> io::Result<()> {
        match kind {
            EntryKind::Dir => self.fs.remove_dir(path),
            EntryKind::File | EntryKind::Link | EntryKind::Special => self.fs.remove_file(path),
        }
    }

    fn remove_copied(&self, path: &ServerPath, seen: EntryKind) -> io::Result<()> {
        self.remove(path, seen)
    }

    fn set_modified(&self, path: &ServerPath, time: Timestamp) {
        let _ = self.fs.set_modified(path, time);
    }

    fn same_path(&self, a: &ServerPath, b: &ServerPath) -> bool {
        a == b
    }

    fn is_under(&self, path: &ServerPath, folder: &ServerPath) -> bool {
        path.is_under(folder)
    }

    fn link_to_dir(&self, _path: &ServerPath, entry: &Entry) -> bool {
        entry.item_meta().kind.is_folder()
    }

    fn takes_folder(&self, path: &ServerPath, entry: &Entry) -> bool {
        match entry.kind() {
            EntryKind::Dir => true,
            EntryKind::Link => self.link_to_dir(path, entry),
            EntryKind::File | EntryKind::Special => false,
        }
    }

    fn folder_reads(&self) -> FolderReads {
        self.reads
    }

    fn item_path(&self, path: &ServerPath) -> ItemPath {
        ItemPath::Remote(RemotePath { server: self.server.clone(), path: path.clone() })
    }
}

/// A new file on a server; [`VfsWriter::abort`] removes it. Dropped without `finish` or `abort` (only while a panic
/// unwinds), the partial file stays on the server: removing it would block on the network.
struct Upload {
    writer: Option<Box<dyn RemoteWriter>>,
    fs: Arc<dyn RemoteFs>,
    path: ServerPath,
}

impl Upload {
    /// Ends the upload, then removes its file.
    fn discard(&mut self, writer: Box<dyn RemoteWriter>) {
        drop(writer);
        let _ = self.fs.remove_file(&self.path);
    }
}

impl Write for Upload {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.writer.as_mut().ok_or(io::ErrorKind::BrokenPipe)?.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.writer.as_mut().ok_or(io::ErrorKind::BrokenPipe)?.flush()
    }
}

impl VfsWriter for Upload {
    fn finish(mut self: Box<Self>) -> io::Result<()> {
        let mut writer = self.writer.take().ok_or(io::ErrorKind::BrokenPipe)?;
        if let Err(e) = writer.flush() {
            self.discard(writer);
            return Err(e);
        }
        let finished = writer.finish();
        if finished.is_err() {
            let _ = self.fs.remove_file(&self.path);
        }
        finished
    }

    fn abort(mut self: Box<Self>) {
        if let Some(writer) = self.writer.take() {
            self.discard(writer);
        }
    }
}
