//! One end of a transfer: an item on this computer or on a server, with the few operations copying, moving and
//! deleting need. Local links are followed for files (a server cannot take a link); a link to a folder is not
//! walked into (it could lead in circles).

use super::{RemoteFs, RemotePath, RemoteWriter};
use crate::dir_reader::meta_from_std;
use crate::listing::{ATTR_DIRECTORY, ATTR_LINK, ItemMeta};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone)]
pub(super) enum Endpoint {
    Local(PathBuf),
    Remote(Arc<dyn RemoteFs>, RemotePath),
}

impl Endpoint {
    /// The path as filemar shows it.
    pub fn path(&self) -> PathBuf {
        match self {
            Endpoint::Local(p) => p.clone(),
            Endpoint::Remote(_, r) => r.to_path(),
        }
    }

    pub fn name(&self) -> String {
        match self {
            Endpoint::Local(p) => p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            Endpoint::Remote(_, r) => r.name().to_owned(),
        }
    }

    pub fn join(&self, name: &str) -> Endpoint {
        match self {
            Endpoint::Local(p) => Endpoint::Local(p.join(name)),
            Endpoint::Remote(fs, r) => Endpoint::Remote(fs.clone(), r.join(name)),
        }
    }

    pub fn parent(&self) -> Option<Endpoint> {
        match self {
            Endpoint::Local(p) => p.parent().map(|p| Endpoint::Local(p.to_path_buf())),
            Endpoint::Remote(fs, r) => r.parent().map(|r| Endpoint::Remote(fs.clone(), r)),
        }
    }

    /// Both on this computer, or both on the same server.
    pub(crate) fn same_side(&self, other: &Endpoint) -> bool {
        match (self, other) {
            (Endpoint::Local(_), Endpoint::Local(_)) => true,
            (Endpoint::Remote(_, a), Endpoint::Remote(_, b)) => a.server == b.server,
            _ => false,
        }
    }

    /// `self` is `other` or lies inside it (same side only).
    pub fn is_under(&self, other: &Endpoint) -> bool {
        match (self, other) {
            (Endpoint::Local(a), Endpoint::Local(b)) => a.starts_with(b),
            (Endpoint::Remote(_, a), Endpoint::Remote(_, b)) if a.server == b.server => {
                a.path == b.path || b.is_root() || a.path.strip_prefix(&b.path).is_some_and(|r| r.starts_with('/'))
            }
            _ => false,
        }
    }

    /// What the item is; `None` when it does not exist. A local link reports its target (a broken one itself).
    pub fn meta(&self) -> io::Result<Option<ItemMeta>> {
        let found = match self {
            Endpoint::Local(p) => match fs::metadata(p).or_else(|_| fs::symlink_metadata(p)) {
                Ok(m) => {
                    let mut meta = meta_from_std(&m);
                    if fs::symlink_metadata(p).is_ok_and(|l| l.file_type().is_symlink()) {
                        meta.attrs |= ATTR_LINK;
                    }
                    Ok(meta)
                }
                Err(e) => Err(e),
            },
            Endpoint::Remote(fs, r) => fs.stat(&r.path).map(|m| m.meta),
        };
        match found {
            Ok(meta) => Ok(Some(meta)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// The folder's items (name, what it is; links to folders keep [`ATTR_LINK`]); a cancel ends it with
    /// [`Cancelled`](crate::control::Cancelled).
    pub fn list(&self, control: &crate::control::Control) -> io::Result<Vec<(String, ItemMeta)>> {
        let mut out = Vec::new();
        match self {
            Endpoint::Local(p) => {
                for entry in fs::read_dir(p)? {
                    if control.is_cancelled() {
                        return Err(crate::control::Cancelled.into());
                    }
                    let entry = entry?;
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if let Some(meta) = Endpoint::Local(entry.path()).meta()? {
                        out.push((name, meta));
                    }
                }
            }
            Endpoint::Remote(fs, r) => {
                fs.list(&r.path, &mut |name, meta| out.push((name.to_owned(), meta)), control)?
            }
        }
        Ok(out)
    }

    pub fn open_read(&self) -> io::Result<Box<dyn Read + Send>> {
        match self {
            Endpoint::Local(p) => Ok(Box::new(File::open(p)?)),
            Endpoint::Remote(fs, r) => fs.open_read(&r.path),
        }
    }

    pub fn create(&self) -> io::Result<Box<dyn RemoteWriter>> {
        match self {
            Endpoint::Local(p) => Ok(Box::new(LocalWriter(File::create(p)?))),
            Endpoint::Remote(fs, r) => fs.create(&r.path),
        }
    }

    pub fn make_dir(&self) -> io::Result<()> {
        match self {
            Endpoint::Local(p) => fs::create_dir(p),
            Endpoint::Remote(fs, r) => fs.make_dir(&r.path),
        }
    }

    pub fn remove_file(&self) -> io::Result<()> {
        match self {
            Endpoint::Local(p) => fs::remove_file(p),
            Endpoint::Remote(fs, r) => fs.remove_file(&r.path),
        }
    }

    pub fn remove_dir(&self) -> io::Result<()> {
        match self {
            Endpoint::Local(p) => fs::remove_dir(p),
            Endpoint::Remote(fs, r) => fs.remove_dir(&r.path),
        }
    }

    /// Renames to `to` on the same side.
    pub fn rename(&self, to: &Endpoint) -> io::Result<()> {
        match (self, to) {
            (Endpoint::Local(a), Endpoint::Local(b)) => fs::rename(a, b),
            (Endpoint::Remote(fs, a), Endpoint::Remote(_, b)) => fs.rename(&a.path, &b.path),
            _ => Err(io::ErrorKind::Unsupported.into()),
        }
    }

    /// Best effort.
    pub fn set_modified(&self, secs: i64) {
        if secs <= 0 {
            return;
        }
        match self {
            Endpoint::Local(p) => {
                let _ = filetime::set_file_mtime(p, filetime::FileTime::from_unix_time(secs, 0));
            }
            Endpoint::Remote(fs, r) => {
                let _ = fs.set_modified(&r.path, secs);
            }
        }
    }
}

/// Whether `meta` is a folder to walk into (not a link to one).
pub(super) fn is_walkable_dir(meta: &ItemMeta) -> bool {
    meta.attrs & ATTR_DIRECTORY != 0 && meta.attrs & ATTR_LINK == 0
}

struct LocalWriter(File);

impl Write for LocalWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

impl RemoteWriter for LocalWriter {
    fn finish(self: Box<Self>) -> io::Result<()> {
        Ok(())
    }
}

/// The local path's endpoint, or the remote one through `connect`.
pub(super) fn endpoint_of(
    path: &Path,
    connect: &mut dyn FnMut(&super::Server) -> io::Result<Arc<dyn RemoteFs>>,
) -> io::Result<Endpoint> {
    match RemotePath::parse(path) {
        Some(r) => Ok(Endpoint::Remote(connect(&r.server)?, r)),
        None => Ok(Endpoint::Local(path.to_path_buf())),
    }
}
