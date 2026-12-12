//! Thumbnails from the freedesktop thumbnail cache (`~/.cache/thumbnails/<size>/<md5 of URI>.png`). A missing one is
//! created with the desktop's thumbnailer and stored there ([`super::thumbnailers`]); the own image decoder is the
//! last fallback (no thumbnailer installed for the type), and what it makes is stored there as well.

use super::thumb_cache::{CacheSize, cache_name, mtime_secs, stored_mtime};
use super::xdg;
use crate::common::image_util::decode;
use crate::types::Image;
use std::path::{Path, PathBuf};

/// Cached thumbnail files for `path`. `big_enough`: the size folders that hold `size` px, the best fitting first;
/// otherwise the smaller ones, the biggest first.
fn candidates(root: &Path, path: &Path, size: u32, big_enough: bool) -> Vec<PathBuf> {
    let name = cache_name(path);
    let first = CacheSize::for_px(size) as usize;
    let all = &CacheSize::ALL;
    let folders: Vec<CacheSize> =
        if big_enough { all[first..].to_vec() } else { all[..first].iter().rev().copied().collect() };
    folders.into_iter().map(|s| root.join(s.folder()).join(&name)).collect()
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

/// The freedesktop thumbnail cache's folder, which every program of the user's shares.
pub(super) fn cache_root() -> std::path::PathBuf {
    xdg::cache_home().join("thumbnails")
}

/// The thumbnail of `path` at up to `size` px. A cached one of a smaller size folder is taken only when no big
/// one can be made: other programs fill the 128 px folder, and large icons would show it small.
pub(super) fn thumbnail(path: &Path, size: u32) -> Option<Image> {
    let root = cache_root();
    if let Some(img) = find_cached(&root, path, size, true).and_then(|data| decode(&data, size)) {
        return Some(img);
    }
    if let Some(thumb) = super::thumbnailers::create(&root, path, size)
        && let Some(img) = std::fs::read(&thumb).ok().and_then(|data| decode(&data, size))
    {
        return Some(img);
    }
    super::thumbnailers::create_decoded(&root, path, size)
        .or_else(|| find_cached(&root, path, size, false).and_then(|data| decode(&data, size)))
}
