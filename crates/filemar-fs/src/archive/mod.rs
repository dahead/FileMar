//! Archives (ZIP, tar, tar.gz/xz/zst) as read-only folders, extracting them (also 7z) and compressing into any of them
//! but 7z, also as file operations of the app.
//!
//! A path inside an archive looks like `C:\x\a.zip\sub\dir`: the first component with an archive ending
//! ([`ArchiveFormat::browsable`]) that is an existing file is the archive, the rest is the folder inside it.

mod cache;
mod compress;
mod entry;
mod extract;
mod extract_job;
mod index;
mod meter;
mod path;
mod source;
mod tar;
mod walk;
mod write;
mod write_tar;

pub use crate::path::ArchiveFormat;
pub use cache::open_cached;
pub use compress::{archive_name, compress_job};
pub use entry::{ArchiveEntry, Link};
pub use extract::{extract, extract_here, extract_with};
pub use extract_job::extract_job;
pub use index::ArchiveIndex;
pub use path::split_archive_path;
pub use write::{Existing, ExtractResult};
