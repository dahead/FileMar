//! Reading folders on this computer for lists and recursive work (folder sizes, searches, file operations): the
//! platform layer provides a fast native [`DirReader`] with full attributes. It reads only folders of the file
//! system ([`LocalPath`]); the virtual places (This PC, a server's share list) are listed by ports of their own.

use crate::control::{Cancelled, Control};
use crate::listing::{Attr, Attrs, Hidden, ItemKind, ItemMeta};
use crate::path::LocalPath;
use crate::time::Timestamp;
use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::fs::Metadata;
use std::io;
use std::path::{Path, PathBuf};

/// What a walk that adds up sizes has to know about the file systems at and below its root
/// ([`DirReader::volumes`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Volumes {
    /// Folders below the root where another file system is mounted. They count as a folder and are not entered:
    /// what lies there takes no room on the root's disk (another disk, a network share, `/proc`).
    pub mount_points: HashSet<PathBuf>,
    /// The root lies in a file system whose file sizes are invented (`/proc/kcore` "has" 128 TB): its files are
    /// counted, their bytes are not.
    pub no_sizes: bool,
}

impl Volumes {
    /// Whether a walk enters the folder `path` whose entry has `attrs`: not a mount point, and a link only where
    /// the platform says so (cloud folders).
    pub fn enters(&self, reader: &dyn DirReader, path: &LocalPath, attrs: Attrs) -> bool {
        if attrs.has(Attr::Reparse) {
            return reader.enter_link(path);
        }
        !self.mount_points.contains(path.as_path())
    }
}

pub trait DirReader: Send + Sync {
    /// The file systems at and below `root`, read once before a walk that adds up sizes. Default: nothing known,
    /// everything is entered and counted.
    fn volumes(&self, _root: &LocalPath) -> Volumes {
        Volumes::default()
    }

    /// Calls `visit` for every entry of `dir` (without `.` and `..`), each name once: an entry the file system
    /// lists for a name it listed before is left out, so sizes, searches and file operations reach every file
    /// once. Links are reported, not followed: a link to a folder is a [`ItemKind::Link`] to a folder with
    /// [`Attr::Reparse`].
    fn read_dir(&self, dir: &LocalPath, visit: &mut dyn FnMut(&OsStr, ItemMeta)) -> io::Result<()>;

    /// Like [`DirReader::read_dir`], but ends early once `control` is cancelled, so a list that leaves a slow folder
    /// (a network share) does not read it to its end. Stopped, it fails with [`Cancelled`]: what `visit` got is
    /// partial. Default: `visit` is no longer called once cancelled, the folder is still read to its end.
    fn read_dir_until(
        &self,
        dir: &LocalPath,
        visit: &mut dyn FnMut(&OsStr, ItemMeta),
        control: &Control,
    ) -> io::Result<()> {
        let mut stopped = false;
        self.read_dir(dir, &mut |name, meta| {
            stopped = stopped || control.is_cancelled();
            if !stopped {
                visit(name, meta);
            }
        })?;
        if stopped { Err(Cancelled.into()) } else { Ok(()) }
    }

    /// Like [`DirReader::read_dir_until`], but with every entry the file system lists: one whose name it listed
    /// before comes too, with what is wrong with it in [`ItemMeta::fs_error`]
    /// ([`FileSystemError`](crate::listing::FileSystemError)). For the list that shows a folder as it is. Default:
    /// [`DirReader::read_dir_until`] (a reader whose file systems list no name twice).
    fn list_dir(&self, dir: &LocalPath, visit: &mut dyn FnMut(&OsStr, ItemMeta), control: &Control) -> io::Result<()> {
        self.read_dir_until(dir, visit, control)
    }

    /// Calls `visit` with the name of every subfolder of `dir` that `hidden` lets through, without reading the
    /// metadata of every entry (subfolder picker, address completion). A link to a folder counts as a folder.
    /// Default: [`subfolders_of`] (a full [`DirReader::read_dir`]).
    fn read_subfolders(&self, dir: &LocalPath, hidden: Hidden, visit: &mut dyn FnMut(&OsStr)) -> io::Result<()> {
        subfolders_of(self, dir, hidden, visit)
    }

    /// Should a recursive walk enter this linked folder? Default: never (avoids cycles and double counting).
    /// The Windows layer enters cloud folders (OneDrive roots are reparse points).
    fn enter_link(&self, _path: &LocalPath) -> bool {
        false
    }

    /// Metadata of the entries `names` of `dir` (`None`: the entry does not exist). Used for watcher changes, so
    /// a few changed entries never re-read the whole folder.
    fn stat_names(&self, dir: &LocalPath, names: &[OsString], out: &mut dyn FnMut(&OsStr, Option<ItemMeta>)) {
        for name in names {
            out(name, stat_std(&dir.join(name)));
        }
    }
}

/// [`DirReader::read_subfolders`] through a full [`DirReader::read_dir`] (readers whose enumeration delivers the
/// attributes anyway).
pub fn subfolders_of<R: DirReader + ?Sized>(
    reader: &R,
    dir: &LocalPath,
    hidden: Hidden,
    visit: &mut dyn FnMut(&OsStr),
) -> io::Result<()> {
    reader.read_dir(dir, &mut |name, meta| {
        if meta.kind.is_folder() && hidden.shows(meta.attrs.has(Attr::Hidden)) {
            visit(name);
        }
    })
}

/// Metadata of one entry via `std::fs` (link not followed; a link to a folder counts as a folder; dot = hidden).
pub fn stat_std(path: &Path) -> Option<ItemMeta> {
    let link_meta = path.symlink_metadata().ok()?;
    let mut meta = meta_from_std(&link_meta);
    if link_meta.file_type().is_symlink() {
        meta.attrs.insert(Attr::Reparse);
        let to_folder = path.metadata().is_ok_and(|m| m.is_dir());
        meta.kind = ItemKind::Link { to_folder };
        if to_folder {
            meta.size = 0;
        }
    }
    if let Some(name) = path.file_name() {
        meta.attrs = meta.attrs.with_unix_name(name.as_encoded_bytes());
    }
    Some(meta)
}

/// Item metadata from `std::fs::Metadata` (directory, read-only, size, times).
pub fn meta_from_std(m: &Metadata) -> ItemMeta {
    let mut attrs = Attrs::NONE;
    if m.permissions().readonly() {
        attrs.insert(Attr::ReadOnly);
    }
    ItemMeta {
        kind: if m.is_dir() { ItemKind::Folder } else { ItemKind::File },
        attrs,
        size: if m.is_dir() { 0 } else { m.len() },
        modified: m.modified().ok().and_then(Timestamp::from_system),
        created: m.created().ok().and_then(Timestamp::from_system),
        accessed: m.accessed().ok().and_then(Timestamp::from_system),
        // std has no portable change time, size on disk or link count; the platform readers fill them.
        ..ItemMeta::default()
    }
}
