//! Whether a file changed since it was looked at: [`FileStamp`], its size and modification time, the key of what is
//! kept from a file's content (an archive's index, a local copy).

use crate::listing::ItemMeta;
use std::fs::Metadata;
use std::io;
use std::path::Path;
use std::time::SystemTime;

/// A file's size and modification time. The time keeps the file system's full precision (unlike
/// [`Timestamp`](crate::time::Timestamp)), so a file written again within the same second reads as changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FileStamp {
    pub size: u64,
    /// `None` where the file system keeps no time.
    pub modified: Option<SystemTime>,
}

impl FileStamp {
    /// The stamp of the file `meta` describes.
    pub fn of(meta: &Metadata) -> FileStamp {
        FileStamp { size: meta.len(), modified: meta.modified().ok() }
    }

    /// The stamp of an item as a listing describes it (a server's: its times have whole seconds).
    pub fn listed(meta: &ItemMeta) -> FileStamp {
        FileStamp { size: meta.size, modified: meta.modified.map(|t| t.to_system()) }
    }

    /// The stamp of the file at `path` (a link is followed). Blocking.
    pub fn read(path: &Path) -> io::Result<FileStamp> {
        std::fs::metadata(path).map(|meta| FileStamp::of(&meta))
    }
}
