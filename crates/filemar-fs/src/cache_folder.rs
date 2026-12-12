//! A folder of files a program made to be faster and can make again ([`CacheFolder`]), and emptying it.

use std::io;
use std::path::{Path, PathBuf};

/// A folder holding nothing but files that can be made again: thumbnails, stills of videos, waveforms. Emptying it
/// loses nothing but time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CacheFolder(PathBuf);

impl CacheFolder {
    /// The cache in `folder` (which need not exist).
    pub fn at(folder: impl Into<PathBuf>) -> CacheFolder {
        CacheFolder(folder.into())
    }

    /// Removes every file below the folder; the folder and its subfolders stay, so whoever fills the cache finds
    /// them as before. Links are removed, never followed. A folder that does not exist is empty already. Goes on
    /// after a file that cannot be removed and returns the first such error. Blocking: worker threads only.
    pub fn clear(&self) -> io::Result<()> {
        match clear_below(&self.0) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}

/// Removes the files below `folder`; the first error, after everything else was tried.
fn clear_below(folder: &Path) -> io::Result<()> {
    let mut first = Ok(());
    let mut keep = |result: io::Result<()>| {
        if first.is_ok() {
            first = result;
        }
    };
    for entry in std::fs::read_dir(folder)? {
        let result = entry.and_then(|entry| {
            // The entry's own type: a link to a folder is removed like a file.
            if entry.file_type()?.is_dir() { clear_below(&entry.path()) } else { std::fs::remove_file(entry.path()) }
        });
        keep(result);
    }
    first
}
