//! Archives (ZIP, tar, tar.gz/xz/zst) as read-only folders, extracting them (also 7z) and compressing into any of them
//! but 7z, also as file operations of the app.
//!
//! A folder inside an archive is a place of its own (`Place::Archive`: the archive file, its format and the folder
//! inside it, an `ArchivePath`).

mod cache;
mod compress;
mod entry;
mod extract;
mod extract_job;
mod index;
mod meter;
mod source;
mod tar;
mod walk;
mod write;
mod write_tar;

pub use crate::path::{ArchiveFile, ArchiveFormat, FolderFormat, TarCompression};
pub use cache::open_cached;
pub use compress::{CompressionLevel, Effort, archive_name, compress_job};
pub use entry::{ArchiveEntry, EntryIndex, EntryKind, Link};
pub use extract::{extract, extract_here, extract_with};
pub use extract_job::extract_job;
pub use index::ArchiveIndex;
pub use write::{Existing, ExtractError, ExtractResult};
