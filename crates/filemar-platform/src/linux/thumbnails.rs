//! Thumbnails from the freedesktop thumbnail cache (`~/.cache/thumbnails/<size>/<md5 of URI>.png`). A missing one is
//! created with the desktop's thumbnailer and stored there ([`super::thumbnailers`]); the own image decoder is the
//! last fallback (no thumbnailer installed for the type).

use super::thumb_cache::{cache_name, mtime_secs, stored_mtime};
use super::xdg;
use crate::common::image_util::decode;
use crate::types::Image;
use std::path::{Path, PathBuf};

/// Cache folders with their pixel size, smallest first.
const SIZES: &[(&str, u32)] = &[("normal", 128), ("large", 256), ("x-large", 512), ("xx-large", 1024)];

/// Cached thumbnail files for `path`. `big_enough`: the size folders that hold `size` px, the best fitting first;
/// otherwise the smaller ones, the biggest first.
fn candidates(root: &Path, path: &Path, size: u32, big_enough: bool) -> Vec<PathBuf> {
    let name = cache_name(path);
    let first = SIZES.iter().position(|(_, px)| *px >= size).unwrap_or(SIZES.len() - 1);
    let folders: Vec<usize> = if big_enough { (first..SIZES.len()).collect() } else { (0..first).rev().collect() };
    folders.into_iter().map(|i| root.join(SIZES[i].0).join(&name)).collect()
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
pub(super) fn thumbnail(path: &Path, size: u32) -> Option<Image> {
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
