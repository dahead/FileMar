//! Thumbnails from the freedesktop thumbnail cache (`~/.cache/thumbnails/<size>/<md5 of URI>.png`). A missing one is
//! created with the desktop's thumbnailer and stored there ([`super::thumbnailers`]); the own image decoder is the
//! last fallback (no thumbnailer installed for the type).

use super::xdg;
use crate::common::image_util::decode;
use crate::types::Image;
use md5::{Digest, Md5};
use std::path::{Path, PathBuf};

/// Cache folders with their pixel size, smallest first.
const SIZES: &[(&str, u32)] = &[("normal", 128), ("large", 256), ("x-large", 512), ("xx-large", 1024)];

pub(crate) fn cache_name(path: &Path) -> String {
    let digest = Md5::digest(xdg::file_uri(path).as_bytes());
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    format!("{hex}.png")
}

/// Cached thumbnail files for `path`. `big_enough`: the size folders that hold `size` px, the best fitting first;
/// otherwise the smaller ones, the biggest first.
fn candidates(root: &Path, path: &Path, size: u32, big_enough: bool) -> Vec<PathBuf> {
    let name = cache_name(path);
    let first = SIZES.iter().position(|(_, px)| *px >= size).unwrap_or(SIZES.len() - 1);
    let folders: Vec<usize> = if big_enough { (first..SIZES.len()).collect() } else { (0..first).rev().collect() };
    folders.into_iter().map(|i| root.join(SIZES[i].0).join(&name)).collect()
}

/// The file's modification time in whole seconds, as `Thumb::MTime` stores it.
pub(crate) fn mtime_secs(path: &Path) -> Option<u64> {
    let time = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
    Some(time.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs())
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

/// The first cached thumbnail made for the file as it is now: its `Thumb::MTime` equals the file's time (a file
/// replaced by an older one – `cp -p`, a restore, an extraction – is not newer than the thumbnail, but differs).
/// Returns the thumbnail's bytes (the file's time is read once). `big_enough`: see [`candidates`].
fn find_cached(root: &Path, path: &Path, size: u32, big_enough: bool) -> Option<Vec<u8>> {
    let file_time = mtime_secs(path)?;
    candidates(root, path, size, big_enough)
        .into_iter()
        .filter_map(|t| std::fs::read(t).ok())
        .find(|data| stored_mtime(data) == Some(file_time))
}

/// The thumbnail of `path` at up to `size` px. A cached one of a smaller size folder is taken only when no big
/// one can be made: other programs fill the 128 px folder, and large icons would show it small.
pub fn thumbnail(path: &Path, size: u32) -> Option<Image> {
    let root = xdg::cache_home().join("thumbnails");
    if let Some(img) = find_cached(&root, path, size, true).and_then(|data| decode(&data, size)) {
        return Some(img);
    }
    if let Some(thumb) = super::thumbnailers::create(&root, path, size)
        && let Some(img) = std::fs::read(&thumb).ok().and_then(|data| decode(&data, size))
    {
        return Some(img);
    }
    crate::common::thumbnail::image_thumbnail(path, size)
        .or_else(|| find_cached(&root, path, size, false).and_then(|data| decode(&data, size)))
}
