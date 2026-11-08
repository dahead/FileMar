//! Reading folders for recursive work (folder sizes, searches, file operations). The platform layer provides
//! a fast native [`DirReader`] with full attributes; [`StdDirReader`] is the portable fallback.

use crate::listing::{ATTR_DIRECTORY, ATTR_HIDDEN, ATTR_LINK, ATTR_READONLY, ATTR_REPARSE, ItemMeta};
use std::ffi::{OsStr, OsString};
use std::fs::Metadata;
use std::io;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub trait DirReader: Send + Sync {
    /// Calls `visit` for every entry of `dir` (without `.` and `..`). Links are reported, not followed:
    /// a link to a folder has `ATTR_DIRECTORY | ATTR_REPARSE`.
    fn read_dir(&self, dir: &Path, visit: &mut dyn FnMut(&OsStr, ItemMeta)) -> io::Result<()>;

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
        // std has no portable change time; the platform readers fill it.
        changed: 0,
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
