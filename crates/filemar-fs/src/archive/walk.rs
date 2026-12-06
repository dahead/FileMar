//! The items a new archive is written from: every folder, file and link below the sources, depth first in name
//! order, with what had to be left out.

use super::meter::Meter;
use crate::path::ArchivePath;
use crate::transfer::{OpCause, OpError};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Items that are not in the archive, each with the reason.
pub(super) type Skipped = Vec<OpError>;

/// The items to write and where their progress goes.
pub(super) struct Walk<'a> {
    sources: &'a [PathBuf],
    /// The archive itself is never written into itself.
    target: &'a Path,
    meter: Meter<'a>,
    /// What was left out so far (the tar.zst writer walks on a thread of its own).
    skipped: Mutex<Skipped>,
}

/// One item to write: its path on disk, its name in the archive and its metadata.
pub(super) enum Item {
    Dir(ArchivePath, fs::Metadata),
    /// An opened file and its path: an item that cannot be read never starts an entry.
    File(File, PathBuf, ArchivePath, fs::Metadata),
    /// A symbolic link and its target text.
    Link(PathBuf, ArchivePath, fs::Metadata),
}

impl<'a> Walk<'a> {
    pub(super) fn new(sources: &'a [PathBuf], target: &'a Path, meter: Meter<'a>) -> Self {
        Walk { sources, target, meter, skipped: Mutex::default() }
    }

    /// Where the items' bytes are counted and the work is cancelled.
    pub(super) fn meter(&self) -> Meter<'a> {
        self.meter
    }

    /// What was left out, with the reasons.
    pub(super) fn into_skipped(self) -> Skipped {
        self.skipped.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Leaves `path` out of the archive and remembers why.
    pub(super) fn skip(&self, path: &Path, reason: impl Into<OpCause>) {
        let mut skipped = self.skipped.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        skipped.push(OpError::new(path.to_path_buf(), reason));
    }

    /// Visits every folder, file and link below the sources, depth first in name order. An error of `visit` ends
    /// the walk (the archive cannot be written); an item that cannot be read is skipped.
    pub(super) fn each(&self, mut visit: impl FnMut(Item) -> io::Result<()>) -> io::Result<()> {
        // (path on disk, name in the archive)
        let mut stack: Vec<(PathBuf, ArchivePath)> =
            self.sources.iter().map(|p| (p.clone(), ArchivePath::of_name(&source_name(p)))).collect();
        stack.reverse();
        while let Some((path, name)) = stack.pop() {
            self.meter.control.checkpoint()?;
            if path == self.target {
                continue;
            }
            self.meter.progress.set_current(&path);
            self.meter.progress.add_items(1);
            let meta = match fs::symlink_metadata(&path) {
                Ok(meta) => meta,
                Err(e) => {
                    self.skip(&path, e);
                    continue;
                }
            };
            if meta.is_dir() {
                // A folder that cannot be read is stored empty; an entry of it that cannot be read is left out
                // (named by its folder: its own name is not known).
                let mut children: Vec<_> = match fs::read_dir(&path) {
                    Ok(entries) => entries
                        .filter_map(|entry| match entry {
                            Ok(entry) => Some(entry.file_name()),
                            Err(e) => {
                                self.skip(&path, e);
                                None
                            }
                        })
                        .collect(),
                    Err(e) => {
                        self.skip(&path, e);
                        Vec::new()
                    }
                };
                children.sort();
                for child in children.into_iter().rev() {
                    let child_name = name.join(&child.to_string_lossy());
                    stack.push((path.join(child), child_name));
                }
                visit(Item::Dir(name, meta))?;
            } else if meta.is_file() {
                match File::open(&path) {
                    Ok(file) => visit(Item::File(file, path, name, meta))?,
                    Err(e) => self.skip(&path, e),
                }
            } else if meta.file_type().is_symlink() {
                visit(Item::Link(path, name, meta))?;
            } else {
                // A pipe, a socket, a device: reading one would never end.
                self.skip(&path, OpCause::NotStored);
            }
        }
        Ok(())
    }
}

/// The name of a source in the archive: its file name, for a drive or share root the drive letter or share name.
/// (A root has no file name; its entries got absolute paths, `/Windows/...`.)
fn source_name(path: &Path) -> String {
    use std::path::{Component, Prefix};
    if let Some(name) = path.file_name() {
        return name.to_string_lossy().into_owned();
    }
    let prefix = path.components().find_map(|c| match c {
        Component::Prefix(p) => match p.kind() {
            Prefix::Disk(d) | Prefix::VerbatimDisk(d) => Some(char::from(d).to_string()),
            Prefix::UNC(_, share) | Prefix::VerbatimUNC(_, share) => Some(share.to_string_lossy().into_owned()),
            _ => None,
        },
        _ => None,
    });
    prefix.unwrap_or_else(|| "root".to_owned())
}
