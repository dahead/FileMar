//! A server as a [`Vfs`]: paths in filemar's form (`sftp://user@host:port/a/b`), of which the server sees the
//! [`ServerPath`] after its [`Server`]. With [`FolderReads::Twice`], each folder's listing is kept from its first
//! read to its second, so an operation that counts before it works lists every server folder once.

use super::port::{RemoteFs, RemoteWriter};
use crate::control::{Cancelled, Control};
use crate::listing::ItemMeta;
use crate::path::{FileName, RemotePath, Server, ServerPath};
use crate::time::Timestamp;
use crate::vfs::{Entry, EntryKind, Vfs, VfsWriter};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

type Listing = Vec<(FileName, ItemMeta)>;

/// How often an operation reads each folder of a server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderReads {
    Once,
    /// Once to count, once to work: the first listing is kept for the second read.
    Twice,
}

pub struct RemoteVfs {
    fs: Arc<dyn RemoteFs>,
    server: Server,
    /// `sftp://user@host:port`, the start of every path on this server.
    prefix: String,
    memo: Option<Mutex<HashMap<ServerPath, Listing>>>,
}

impl RemoteVfs {
    pub fn new(fs: Arc<dyn RemoteFs>, server: &Server, reads: FolderReads) -> RemoteVfs {
        let memo = match reads {
            FolderReads::Once => None,
            FolderReads::Twice => Some(Mutex::default()),
        };
        RemoteVfs { fs, server: server.clone(), prefix: server.to_string(), memo }
    }

    pub fn fs(&self) -> &Arc<dyn RemoteFs> {
        &self.fs
    }

    /// The path on the server, `None` for a path elsewhere.
    fn on_server(&self, path: &Path) -> Option<ServerPath> {
        RemotePath::parse(path).filter(|at| at.server == self.server).map(|at| at.path)
    }

    fn server_path(&self, path: &Path) -> io::Result<ServerPath> {
        self.on_server(path).ok_or_else(super::bad_address)
    }

    /// The items of `dir`: kept from an earlier read (then forgotten), else from the server.
    fn listing(&self, dir: &ServerPath, control: &Control) -> io::Result<(Listing, bool)> {
        if let Some(memo) = &self.memo
            && let Some(kept) = memo.lock().unwrap_or_else(PoisonError::into_inner).remove(dir)
        {
            return Ok((kept, true));
        }
        let mut items = Vec::new();
        self.fs.list(dir, &mut |name, meta| items.push((name.clone(), meta)), control)?;
        Ok((items, false))
    }
}

impl Vfs for RemoteVfs {
    fn list(&self, dir: &Path, visit: &mut dyn FnMut(&Path, io::Result<Entry>), control: &Control) -> io::Result<()> {
        let on_server = self.server_path(dir)?;
        let (items, kept) = self.listing(&on_server, control)?;
        for (name, meta) in &items {
            if control.is_cancelled() {
                return Err(Cancelled.into());
            }
            visit(&self.join(dir, name.as_ref()), Ok(Entry::remote(*meta)));
        }
        if !kept && let Some(memo) = &self.memo {
            memo.lock().unwrap_or_else(PoisonError::into_inner).insert(on_server, items);
        }
        Ok(())
    }

    fn stat(&self, path: &Path) -> io::Result<Option<Entry>> {
        match self.fs.stat(&self.server_path(path)?) {
            Ok(meta) => Ok(Some(Entry::remote(meta.meta))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn open_read(&self, path: &Path) -> io::Result<Box<dyn Read + Send>> {
        self.fs.open_read(&self.server_path(path)?)
    }

    fn create(&self, path: &Path) -> io::Result<Box<dyn VfsWriter>> {
        let on_server = self.server_path(path)?;
        let writer = self.fs.create(&on_server)?;
        Ok(Box::new(Upload { writer: Some(writer), fs: self.fs.clone(), path: on_server }))
    }

    fn make_dir(&self, path: &Path) -> io::Result<()> {
        self.fs.make_dir(&self.server_path(path)?)
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.fs.rename(&self.server_path(from)?, &self.server_path(to)?)
    }

    fn remove(&self, path: &Path, kind: EntryKind) -> io::Result<()> {
        let on_server = self.server_path(path)?;
        match kind {
            EntryKind::Dir => self.fs.remove_dir(&on_server),
            EntryKind::File | EntryKind::Link | EntryKind::Special => self.fs.remove_file(&on_server),
        }
    }

    fn set_modified(&self, path: &Path, time: Timestamp) {
        if let Some(on_server) = self.on_server(path) {
            let _ = self.fs.set_modified(&on_server, time);
        }
    }

    fn join(&self, dir: &Path, name: &OsStr) -> PathBuf {
        let (dir, name) = (dir.to_string_lossy(), name.to_string_lossy());
        let name = name.trim_matches('/');
        let mut path = String::with_capacity(dir.len() + 1 + name.len());
        path.push_str(&dir);
        if !dir.ends_with('/') {
            path.push('/');
        }
        path.push_str(name);
        PathBuf::from(path)
    }

    fn parent<'p>(&self, path: &'p Path) -> Option<&'p Path> {
        // The text up to the last `/` of the part on the server (the root keeps its `/`).
        let text = path.to_str()?;
        let on_server = text.strip_prefix(self.prefix.as_str()).filter(|rest| rest.starts_with('/'))?;
        if self.on_server(path)?.is_root() {
            return None;
        }
        let cut = on_server.trim_end_matches('/').rfind('/').unwrap_or(0).max(1);
        Some(Path::new(&text[..self.prefix.len() + cut]))
    }

    fn same_path(&self, a: &Path, b: &Path) -> bool {
        a.as_os_str() == b.as_os_str()
    }

    fn is_under(&self, path: &Path, folder: &Path) -> bool {
        let (Some(a), Some(b)) = (self.on_server(path), self.on_server(folder)) else { return false };
        a.is_under(&b)
    }

    fn link_to_dir(&self, _path: &Path, entry: &Entry) -> bool {
        entry.item_meta().kind.is_folder()
    }
}

/// A new file on a server; removed unless finished.
struct Upload {
    writer: Option<Box<dyn RemoteWriter>>,
    fs: Arc<dyn RemoteFs>,
    path: ServerPath,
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
        let finished = match writer.flush() {
            Ok(()) => writer.finish(),
            Err(e) => {
                drop(writer);
                Err(e)
            }
        };
        if finished.is_err() {
            let _ = self.fs.remove_file(&self.path);
        }
        finished
    }

    fn abort(self: Box<Self>) {}
}

impl Drop for Upload {
    fn drop(&mut self) {
        // The upload ends before its file is removed.
        if self.writer.take().is_some() {
            let _ = self.fs.remove_file(&self.path);
        }
    }
}
