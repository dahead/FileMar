//! One entry of an archive's table of contents, a plain value.

use crate::path::ArchivePath;
use crate::time::Timestamp;

/// What a link entry of an archive (tar, or a ZIP made with links) points to, as the archive says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    /// A symbolic link with this target text.
    Symbolic(String),
    /// Another name for the file stored at this path of the archive.
    Hard(ArchivePath),
}

/// Where a file's data is stored in its archive: its position in ZIP's central directory or in a tar's stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EntryIndex(pub(super) usize);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchiveEntry {
    pub path: ArchivePath,
    /// Last modified (ZIP stores local time); `None` where the archive has no time.
    pub modified: Option<Timestamp>,
    pub kind: EntryKind,
}

/// What an archive entry is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryKind {
    /// A folder, stored in the archive or only there through the paths of its contents.
    Folder,
    /// A file with content.
    File {
        index: EntryIndex,
        size: u64,
        /// The archive marks the file as executable (Unix mode bits).
        executable: bool,
    },
    /// A link, not a file with content.
    Link(Link),
}

impl ArchiveEntry {
    pub fn is_folder(&self) -> bool {
        matches!(self.kind, EntryKind::Folder)
    }

    /// The size of a file's content; `None` for a folder or a link.
    pub fn file_size(&self) -> Option<u64> {
        match self.kind {
            EntryKind::File { size, .. } => Some(size),
            EntryKind::Folder | EntryKind::Link(_) => None,
        }
    }
}
