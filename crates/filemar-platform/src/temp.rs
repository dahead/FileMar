//! filemar's temporary files for the app: one folder per process that only this user can enter, removed when
//! filemar exits, so extracted items and copies neither stay behind nor can be read (or planted) by other users.
//! Never write into the shared temporary folder directly.

use crate::common::temp_dir;
use std::io;
use std::path::PathBuf;

/// Copies kept in this process' temporary folder under a key, so the same thing is not fetched twice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TempCache {
    /// Server files copied for the preview.
    RemotePreview,
    /// Archives that lie inside archives.
    NestedArchive,
}

impl TempCache {
    fn folder_name(self) -> &'static str {
        match self {
            TempCache::RemotePreview => "remote-preview",
            TempCache::NestedArchive => "nested",
        }
    }

    /// The path of the folder for `key` (what is copied and its stamp, hashed); the caller creates and fills it.
    /// The temporary folder itself is created on first use.
    pub fn folder(self, key: u64) -> io::Result<PathBuf> {
        Ok(temp_dir::dir(&crate::NativeTemp)?.join(self.folder_name()).join(format!("{key:016x}")))
    }
}

/// What gets a new folder in this process' temporary folder each time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TempArea {
    /// Server files copied to open them or hand them to another program.
    RemoteOpen,
    /// Items taken out of archives to hand them on.
    Extracted,
}

impl TempArea {
    fn prefix(self) -> &'static str {
        match self {
            TempArea::RemoteOpen => "remote",
            TempArea::Extracted => "zip",
        }
    }

    /// The path of a new folder of this area; the caller creates it. The temporary folder itself is created on
    /// first use.
    pub fn new_folder(self) -> io::Result<PathBuf> {
        temp_dir::subfolder(&crate::NativeTemp, self.prefix())
    }
}

/// Removes the folder with everything in it; called when filemar exits.
pub fn remove() {
    temp_dir::remove();
}
