//! One entry of an archive's table of contents, a plain value.

use crate::time::Timestamp;

/// What a link entry of an archive (tar, or a ZIP made with links) points to, as the archive says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    /// A symbolic link with this target text.
    Symbolic(String),
    /// Another name for the file stored at this path of the archive.
    Hard(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ArchiveEntry {
    /// Full path inside the archive, `/`-separated, without trailing `/`.
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    /// Last modified (ZIP stores local time); `None` where the archive has no time.
    pub modified: Option<Timestamp>,
    /// Index in the archive; `None` for folders that only exist implicitly through their contents.
    pub index: Option<usize>,
    /// The archive marks the file as executable (Unix mode bits).
    pub executable: bool,
    /// A link, not a file with content (tar).
    pub link: Option<Link>,
}
