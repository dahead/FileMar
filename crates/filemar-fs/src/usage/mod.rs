//! What takes space and what a file holds: the disk usage tree with its treemap layout, folder sizes, file hashes
//! and media details.

mod disk_usage;
mod folder_sizes;
mod hash;
mod media;

pub use disk_usage::{
    FILES_PER_FOLDER, Node, NodeKind, NodeName, Rect, ScanProgress, UsageId, UsageTree, scan as scan_usage, squarify,
};
pub use folder_sizes::{FolderSize, compute as folder_sizes};
pub(crate) use hash::open_regular;
pub use hash::{Digest, HashAlgorithm, file_hash, sha256_file, to_hex};
pub use media::{Dimensions, MediaFormat, MediaInfo, format_duration, read as read_media};
