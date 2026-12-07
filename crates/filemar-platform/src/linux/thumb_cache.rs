//! The freedesktop thumbnail cache's file names and stamps (Thumbnail Managing Standard), shared by reading the
//! cache and by the thumbnailers that fill it.

use super::xdg;
use filemar_fs::time::Timestamp;
use md5::{Digest, Md5};
use std::path::Path;
use std::time::SystemTime;

/// A size folder of the cache, smallest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CacheSize {
    Normal,
    Large,
    XLarge,
    XxLarge,
}

impl CacheSize {
    pub(crate) const ALL: [CacheSize; 4] = [CacheSize::Normal, CacheSize::Large, CacheSize::XLarge, CacheSize::XxLarge];

    /// The folder below the cache root.
    pub(crate) fn folder(self) -> &'static str {
        match self {
            CacheSize::Normal => "normal",
            CacheSize::Large => "large",
            CacheSize::XLarge => "x-large",
            CacheSize::XxLarge => "xx-large",
        }
    }

    /// The largest edge of a thumbnail in this folder.
    pub(crate) fn px(self) -> u32 {
        match self {
            CacheSize::Normal => 128,
            CacheSize::Large => 256,
            CacheSize::XLarge => 512,
            CacheSize::XxLarge => 1024,
        }
    }

    /// The smallest folder whose thumbnails have `size` px, else the largest.
    pub(crate) fn for_px(size: u32) -> CacheSize {
        CacheSize::ALL.into_iter().find(|s| s.px() >= size).unwrap_or(CacheSize::XxLarge)
    }
}

/// The cache file name of `path`'s thumbnail: the MD5 of its file URI.
pub(crate) fn cache_name(path: &Path) -> String {
    let digest = Md5::digest(xdg::file_uri(path).as_bytes());
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    format!("{hex}.png")
}

/// The file's modification time in whole seconds, as `Thumb::MTime` stores it.
pub(crate) fn mtime_secs(path: &Path) -> Option<u64> {
    mtime_stamp(std::fs::metadata(path).and_then(|m| m.modified()).ok()?)
}

/// `time` in whole seconds since the epoch, as `Thumb::MTime` stores it; `None` before the epoch.
pub(crate) fn mtime_stamp(time: SystemTime) -> Option<u64> {
    u64::try_from(Timestamp::from_system(time)?.unix()).ok()
}

/// The `Thumb::MTime` a cached thumbnail (or failure entry) was made for, from its PNG text chunks before the
/// image data. The standard makes the tag mandatory: without it the thumbnail is not valid.
pub(crate) fn stored_mtime(png: &[u8]) -> Option<u64> {
    let reader = png::Decoder::new(std::io::Cursor::new(png)).read_info().ok()?;
    let info = reader.info();
    let key = "Thumb::MTime";
    let text = match info.uncompressed_latin1_text.iter().find(|t| t.keyword == key) {
        Some(chunk) => chunk.text.clone(),
        None => info.utf8_text.iter().find(|t| t.keyword == key)?.get_text().ok()?,
    };
    text.trim().parse().ok()
}
