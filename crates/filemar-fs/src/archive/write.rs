//! Writing extracted entries to disk, for ZIP, tar and 7z alike: one file through a temporary name when it replaces
//! another, never through a link (on disk before, or one the archive brings), never outside the target; and what an
//! extraction did.

use super::entry::EntryIndex;
use super::meter::Meter;
use crate::path::ArchivePath;
use crate::time::Timestamp;
use crate::transfer::IoFailure;
use crate::vfs::{Files, remove_entry, temp_sibling};
use filetime::FileTime;
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtractResult {
    /// Top-level paths created in the target folder (for opening, selecting and undo).
    pub created: Vec<PathBuf>,
    pub files: usize,
    /// Files not written because they exist (no overwrite) or point outside the target.
    pub skipped: Vec<ArchivePath>,
    pub errors: Vec<ExtractError>,
    pub cancelled: bool,
}

/// An entry that could not be extracted, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtractError {
    pub path: ArchivePath,
    pub error: IoFailure,
}

/// One file of a ZIP or tar to write: where its data is in the archive and what to write.
pub(super) struct Job {
    pub index: EntryIndex,
    pub out: Output,
}

/// One file to write: where it goes, its path inside the archive and its date.
pub(super) struct Output {
    pub dest: PathBuf,
    pub path: ArchivePath,
    pub modified: Option<Timestamp>,
    /// The archive marks the file as executable.
    pub executable: bool,
}

/// Which folders below the target are links on disk, each folder looked at once (one `lstat`, not one per file).
/// Only for items written before the archive's own links are made: a folder found to be no link stays one.
pub(super) struct DiskLinks<'a> {
    root: &'a Path,
    known: HashMap<PathBuf, bool>,
}

impl<'a> DiskLinks<'a> {
    pub(super) fn new(root: &'a Path) -> Self {
        Self { root, known: HashMap::new() }
    }

    /// True if a folder between the root (excluded) and `dest` is a link on disk: writing `dest` would go through it.
    pub(super) fn below(&mut self, dest: &Path) -> bool {
        dest.parent().is_some_and(|dir| self.is_or_below_link(dir))
    }

    fn is_or_below_link(&mut self, dir: &Path) -> bool {
        if dir == self.root || !dir.starts_with(self.root) {
            return false;
        }
        if let Some(&known) = self.known.get(dir) {
            return known;
        }
        let link = dir.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink())
            || dir.parent().is_some_and(|parent| self.is_or_below_link(parent));
        self.known.insert(dir.to_path_buf(), link);
        link
    }
}

/// What extracting does with a file or link already at an entry's place (a folder always stays).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Existing {
    /// It stays, and the entry is skipped.
    Keep,
    /// The entry takes its place.
    Replace,
}

/// Puts a new item at `dest` through `make` (which creates the path it is given, and leaves nothing behind when it
/// fails). A free name is made directly; an existing file or link is replaced only with [`Existing::Replace`], by an
/// item made under a temporary name next to it that then takes its place: until then the old item stays, and a link
/// there is replaced, never written through. False: something is there and stays (a folder always does).
pub(super) fn place(
    dest: &Path,
    existing: Existing,
    files: &dyn Files,
    make: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<bool> {
    if let Some(dir) = dest.parent() {
        fs::create_dir_all(dir)?;
    }
    let old = match dest.symlink_metadata() {
        Err(_) => {
            return match make(dest) {
                Ok(()) => Ok(true),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(false),
                Err(e) => Err(e),
            };
        }
        Ok(meta) if existing == Existing::Replace && !meta.is_dir() => meta,
        Ok(_) => return Ok(false),
    };
    let temp = temp_sibling(dest);
    if let Err(e) = make(&temp) {
        let _ = remove_entry(&temp);
        return Err(e);
    }
    files.unlock(dest, &old);
    fs::rename(&temp, dest).map(|()| true).inspect_err(|_| {
        let _ = remove_entry(&temp);
    })
}

/// Records in `result` how making the link at `path` went.
pub(super) fn record_one(result: &mut ExtractResult, path: ArchivePath, made: io::Result<bool>) {
    match made {
        Ok(true) => result.files += 1,
        Ok(false) => result.skipped.push(path),
        Err(e) => result.errors.push(ExtractError { path, error: e.into() }),
    }
}

/// Records in `result` how writing the file at `path` went; false once the work is cancelled.
pub(super) fn record(result: &mut ExtractResult, path: ArchivePath, written: io::Result<bool>, meter: Meter) -> bool {
    meter.progress.add_items(1);
    match written {
        Ok(true) => result.files += 1,
        Ok(false) => result.skipped.push(path),
        Err(_) if meter.control.is_cancelled() => {
            result.cancelled = true;
            return false;
        }
        Err(e) => result.errors.push(ExtractError { path, error: e.into() }),
    }
    true
}

/// Paths are written the Windows way here (a value of `std`, so this crate needs no platform switch).
const WINDOWS_PATHS: bool = std::path::MAIN_SEPARATOR == '\\';

/// `root/relative` if it stays inside `root`, else `None`.
pub(super) fn safe_join(root: &Path, relative: &str) -> Option<PathBuf> {
    let mut out = root.to_path_buf();
    for part in relative.split('/') {
        match part {
            "" | "." => {}
            ".." => return None,
            // Windows: a drive (`C:`) or a named stream (`file:stream`). Elsewhere `:` is a character like others.
            p if Path::new(p).is_absolute() || p.contains('\\') => return None,
            // Windows drops a trailing dot or space: `d.` would be the folder `d`.
            p if WINDOWS_PATHS && (p.contains(':') || p.ends_with(['.', ' '])) => return None,
            p => out.push(p),
        }
    }
    out.starts_with(root).then_some(out)
}

/// Writes `data` to the file `out` (dated if the archive has a time, executable if it says so);
/// `Ok(false)` if something is there and stays ([`Existing::Keep`], or it is a folder). A partly written file is
/// removed, and a file it replaces stays until the new one is complete (see [`place`]).
pub(super) fn write_from(data: &mut dyn Read, out: &Output, existing: Existing, meter: Meter) -> io::Result<bool> {
    place(&out.dest, existing, meter.files, |path| {
        let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
        if let Err(e) = io::copy(&mut meter.reader(data), &mut file) {
            drop(file);
            let _ = fs::remove_file(path);
            return Err(e);
        }
        drop(file);
        if out.executable {
            meter.files.set_executable(path);
        }
        if let Some(modified) = out.modified {
            let _ = filetime::set_file_mtime(path, FileTime::from_unix_time(modified.unix(), 0));
        }
        Ok(())
    })
}
