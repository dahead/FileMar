//! Reading folders for recursive work (folder sizes, searches, file operations). The platform layer provides
//! a fast native [`DirReader`] with full attributes; [`StdDirReader`] is the portable fallback.

use crate::listing::{ATTR_DIRECTORY, ATTR_HIDDEN, ATTR_LINK, ATTR_READONLY, ATTR_REPARSE, ItemMeta};
use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::fs::Metadata;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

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
    pub fn enters(&self, reader: &dyn DirReader, path: &Path, attrs: u32) -> bool {
        if attrs & ATTR_REPARSE != 0 {
            return reader.enter_link(path);
        }
        !self.mount_points.contains(path)
    }
}

pub trait DirReader: Send + Sync {
    /// The file systems at and below `root`, read once before a walk that adds up sizes. Default: nothing known,
    /// everything is entered and counted.
    fn volumes(&self, _root: &Path) -> Volumes {
        Volumes::default()
    }

    /// Calls `visit` for every entry of `dir` (without `.` and `..`). Links are reported, not followed:
    /// a link to a folder has `ATTR_DIRECTORY | ATTR_REPARSE`.
    fn read_dir(&self, dir: &Path, visit: &mut dyn FnMut(&OsStr, ItemMeta)) -> io::Result<()>;

    /// Like [`DirReader::read_dir`], but ends early (with `Ok`) once `stop` returns true, so a list that leaves a
    /// slow folder (a network share) does not read it to its end. Default: `visit` is no longer called once
    /// stopped, the folder is still read to its end.
    fn read_dir_until(
        &self,
        dir: &Path,
        visit: &mut dyn FnMut(&OsStr, ItemMeta),
        stop: &(dyn Fn() -> bool + Sync),
    ) -> io::Result<()> {
        self.read_dir(dir, &mut |name, meta| {
            if !stop() {
                visit(name, meta);
            }
        })
    }

    /// Like [`DirReader::read_dir`], and for a virtual folder also calls `label` with an item's display name
    /// ("System (C:)" for `C:\` in This PC). Real folders have no labels.
    fn read_dir_labeled(
        &self,
        dir: &Path,
        visit: &mut dyn FnMut(&OsStr, ItemMeta),
        _label: &mut dyn FnMut(&OsStr, &str),
    ) -> io::Result<()> {
        self.read_dir(dir, visit)
    }

    /// Calls `visit` with the name of every subfolder of `dir` and whether it is hidden, without reading the
    /// metadata of every entry (subfolder picker, address completion). A link to a folder counts as a folder.
    /// Default: [`subfolders_of`] (a full [`DirReader::read_dir`]).
    fn read_subfolders(&self, dir: &Path, visit: &mut dyn FnMut(&OsStr, bool)) -> io::Result<()> {
        subfolders_of(self, dir, visit)
    }

    /// Should a recursive walk enter this linked folder? Default: never (avoids cycles and double counting).
    /// The Windows layer enters cloud folders (OneDrive roots are reparse points).
    fn enter_link(&self, _path: &Path) -> bool {
        false
    }

    /// Metadata of the entries `names` of `dir` (`None`: the entry does not exist). Used for watcher changes, so
    /// a few changed entries never re-read the whole folder.
    fn stat_names(&self, dir: &Path, names: &[OsString], out: &mut dyn FnMut(&OsStr, Option<ItemMeta>)) {
        for name in names {
            out(name, stat_std(&dir.join(name)));
        }
    }
}

/// [`DirReader::read_subfolders`] through a full [`DirReader::read_dir`] (readers whose enumeration delivers the
/// attributes anyway, and virtual folders).
pub fn subfolders_of<R: DirReader + ?Sized>(
    reader: &R,
    dir: &Path,
    visit: &mut dyn FnMut(&OsStr, bool),
) -> io::Result<()> {
    reader.read_dir(dir, &mut |name, meta| {
        if meta.attrs & ATTR_DIRECTORY != 0 {
            visit(name, meta.attrs & ATTR_HIDDEN != 0);
        }
    })
}

/// Metadata of one entry via `std::fs` (link not followed; a link to a folder counts as a folder; dot = hidden).
pub fn stat_std(path: &Path) -> Option<ItemMeta> {
    let link_meta = path.symlink_metadata().ok()?;
    let mut meta = meta_from_std(&link_meta);
    if link_meta.file_type().is_symlink() {
        meta.attrs |= ATTR_REPARSE | ATTR_LINK;
        if path.metadata().is_ok_and(|m| m.is_dir()) {
            meta.attrs |= ATTR_DIRECTORY;
            meta.size = 0;
        }
    }
    if path.file_name().is_some_and(|n| n.as_encoded_bytes().first() == Some(&b'.')) {
        meta.attrs |= ATTR_HIDDEN;
    }
    Some(meta)
}

/// Portable reader on `std::fs`. Hidden = name starts with a dot (the Windows hidden attribute needs the
/// platform layer).
#[derive(Clone, Copy, Debug, Default)]
pub struct StdDirReader;

impl DirReader for StdDirReader {
    fn read_dir(&self, dir: &Path, visit: &mut dyn FnMut(&OsStr, ItemMeta)) -> io::Result<()> {
        for entry in std::fs::read_dir(dir)? {
            let Ok(entry) = entry else { continue };
            let name = entry.file_name();
            let Ok(link_meta) = entry.path().symlink_metadata() else { continue };
            let mut meta = meta_from_std(&link_meta);
            if link_meta.file_type().is_symlink() {
                meta.attrs |= ATTR_REPARSE | ATTR_LINK;
                if entry.path().metadata().is_ok_and(|m| m.is_dir()) {
                    meta.attrs |= ATTR_DIRECTORY;
                    meta.size = 0;
                }
            }
            if name.as_encoded_bytes().first() == Some(&b'.') {
                meta.attrs |= ATTR_HIDDEN;
            }
            visit(&name, meta);
        }
        Ok(())
    }
}

/// Item metadata from `std::fs::Metadata` (directory, read-only, size, times).
pub fn meta_from_std(m: &Metadata) -> ItemMeta {
    let mut attrs = 0;
    if m.is_dir() {
        attrs |= ATTR_DIRECTORY;
    }
    if m.permissions().readonly() {
        attrs |= ATTR_READONLY;
    }
    ItemMeta {
        attrs,
        size: if m.is_dir() { 0 } else { m.len() },
        modified: m.modified().map_or(0, unix_secs),
        created: m.created().map_or(0, unix_secs),
        accessed: m.accessed().map_or(0, unix_secs),
        // std has no portable change time, size on disk or link count; the platform readers fill them.
        ..ItemMeta::default()
    }
}

pub fn unix_secs(t: SystemTime) -> i64 {
    match t.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(e) => -(e.duration().as_secs() as i64),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_entries_with_attributes() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "hello").unwrap();
        std::fs::write(dir.path().join(".hidden"), "").unwrap();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        let mut seen = Vec::new();
        StdDirReader.read_dir(dir.path(), &mut |name, meta| seen.push((name.to_owned(), meta))).unwrap();
        seen.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(seen.len(), 3);
        assert!(seen[0].1.attrs & ATTR_HIDDEN != 0);
        assert_eq!(seen[1].1.size, 5);
        assert!(seen[2].1.attrs & ATTR_DIRECTORY != 0);
        assert!(seen[1].1.modified > 1_600_000_000);
    }
}
