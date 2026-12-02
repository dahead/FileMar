//! filemar's temporary files for the app: one folder per process that only this user can enter, removed when
//! filemar exits, so extracted items and copies neither stay behind nor can be read (or planted) by other users.
//! Never write into the shared temporary folder directly.

use crate::common::temp_dir;
use std::io;
use std::path::PathBuf;

/// This process' temporary folder, created on first use (also after [`remove`]); later calls do not touch the
/// disk.
pub fn dir() -> io::Result<PathBuf> {
    temp_dir::dir(&crate::NativeTemp)
}

/// The path of a new folder `<prefix>-<n>` in this process' temporary folder; the caller creates it.
pub fn subfolder(prefix: &str) -> io::Result<PathBuf> {
    temp_dir::subfolder(&crate::NativeTemp, prefix)
}

/// Removes the folder with everything in it; called when filemar exits.
pub fn remove() {
    temp_dir::remove();
}
