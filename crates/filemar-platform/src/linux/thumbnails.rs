//! Thumbnails from the freedesktop thumbnail cache (`~/.cache/thumbnails/<size>/<md5 of URI>.png`). A missing one is
//! created with the desktop's thumbnailer and stored there ([`super::thumbnailers`]); the own image decoder is the
//! last fallback (no thumbnailer installed for the type).

use super::xdg;
use crate::Image;
use crate::image_util::decode;
use md5::{Digest, Md5};
use std::path::{Path, PathBuf};

/// Cache folders with their pixel size, smallest first.
const SIZES: &[(&str, u32)] = &[("normal", 128), ("large", 256), ("x-large", 512), ("xx-large", 1024)];

pub fn cache_name(path: &Path) -> String {
    let digest = Md5::digest(xdg::file_uri(path).as_bytes());
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    format!("{hex}.png")
}

/// Cached thumbnail files for `path`, best fitting size first (the smallest one that is big enough, then the
/// bigger and smaller ones).
fn candidates(root: &Path, path: &Path, size: u32) -> Vec<PathBuf> {
    let name = cache_name(path);
    let first = SIZES.iter().position(|(_, px)| *px >= size).unwrap_or(SIZES.len() - 1);
    let order = (first..SIZES.len()).chain((0..first).rev());
    order.map(|i| root.join(SIZES[i].0).join(&name)).collect()
}

fn modified(path: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// The first cached thumbnail that is not older than the file (the file's time is read once).
fn find_cached(root: &Path, path: &Path, size: u32) -> Option<PathBuf> {
    let file_time = modified(path)?;
    candidates(root, path, size).into_iter().find(|t| modified(t).is_some_and(|t| t >= file_time))
}

pub fn thumbnail(path: &Path, size: u32) -> Option<Image> {
    let root = xdg::cache_home().join("thumbnails");
    if let Some(thumb) = find_cached(&root, path, size)
        && let Some(img) = std::fs::read(&thumb).ok().and_then(|data| decode(&data, size))
    {
        return Some(img);
    }
    if let Some(thumb) = super::thumbnailers::create(&root, path, size)
        && let Some(img) = std::fs::read(&thumb).ok().and_then(|data| decode(&data, size))
    {
        return Some(img);
    }
    crate::thumbnail::image_thumbnail(path, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_names_follow_the_spec() {
        // Example from the thumbnail specification.
        assert_eq!(cache_name(Path::new("/home/jens/photos/me.png")), "c6ee772d9e49320e97ec29a7eb5b1697.png");
    }

    #[test]
    fn candidate_order() {
        let c = candidates(Path::new("/t"), Path::new("/a.png"), 200);
        let dirs: Vec<_> = c.iter().map(|p| p.parent().unwrap().file_name().unwrap().to_str().unwrap()).collect();
        assert_eq!(dirs, ["large", "x-large", "xx-large", "normal"]);
    }

    #[test]
    fn uses_fresh_cache_entry() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("doc.odt");
        std::fs::write(&file, "not an image").unwrap();
        let root = dir.path().join("cache");
        std::fs::create_dir_all(root.join("normal")).unwrap();
        let thumb = root.join("normal").join(cache_name(&file));
        image::RgbaImage::from_pixel(128, 90, image::Rgba([1, 2, 3, 255])).save(&thumb).unwrap();
        assert_eq!(find_cached(&root, &file, 128).unwrap(), thumb);
    }
}
