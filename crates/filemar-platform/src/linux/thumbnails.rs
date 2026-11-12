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

/// The file's modification time in whole seconds, as `Thumb::MTime` stores it.
pub fn mtime_secs(path: &Path) -> Option<u64> {
    let time = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
    Some(time.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs())
}

/// The `Thumb::MTime` a cached thumbnail (or failure entry) was made for, from its PNG text chunks before the
/// image data. The standard makes the tag mandatory: without it the thumbnail is not valid.
pub fn stored_mtime(png: &[u8]) -> Option<u64> {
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
/// Returns the thumbnail's bytes (the file's time is read once).
fn find_cached(root: &Path, path: &Path, size: u32) -> Option<Vec<u8>> {
    let file_time = mtime_secs(path)?;
    candidates(root, path, size)
        .into_iter()
        .filter_map(|t| std::fs::read(t).ok())
        .find(|data| stored_mtime(data) == Some(file_time))
}

pub fn thumbnail(path: &Path, size: u32) -> Option<Image> {
    let root = xdg::cache_home().join("thumbnails");
    if let Some(img) = find_cached(&root, path, size).and_then(|data| decode(&data, size)) {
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

    /// A PNG thumbnail with the standard's `Thumb::MTime` tag (none with `None`).
    fn write_thumb(path: &Path, mtime: Option<u64>) {
        let file = std::fs::File::create(path).unwrap();
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), 4, 3);
        encoder.set_color(png::ColorType::Rgba);
        if let Some(mtime) = mtime {
            encoder.add_text_chunk("Thumb::MTime".to_owned(), mtime.to_string()).unwrap();
        }
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[7; 4 * 3 * 4]).unwrap();
        writer.finish().unwrap();
    }

    fn set_mtime(path: &Path, secs: u64) {
        let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs);
        std::fs::File::options().write(true).open(path).unwrap().set_modified(time).unwrap();
    }

    fn cache_with(file: &Path, root: &Path, mtime: Option<u64>) {
        std::fs::create_dir_all(root.join("normal")).unwrap();
        write_thumb(&root.join("normal").join(cache_name(file)), mtime);
    }

    #[test]
    fn uses_fresh_cache_entry() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("doc.odt");
        std::fs::write(&file, "not an image").unwrap();
        set_mtime(&file, 1_700_000_000);
        let root = dir.path().join("cache");
        cache_with(&file, &root, Some(1_700_000_000));
        assert!(find_cached(&root, &file, 128).is_some());
    }

    /// The thumbnail counted as valid when it was not older than the file: a file replaced by an older one kept
    /// the old picture.
    #[test]
    fn a_file_replaced_by_an_older_one_gets_a_new_thumbnail() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("photo.jpg");
        std::fs::write(&file, "older content").unwrap();
        set_mtime(&file, 1_600_000_000);
        let root = dir.path().join("cache");
        cache_with(&file, &root, Some(1_700_000_000));
        assert!(find_cached(&root, &file, 128).is_none());
    }

    #[test]
    fn a_thumbnail_without_its_time_is_not_valid() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.png");
        std::fs::write(&file, "x").unwrap();
        let root = dir.path().join("cache");
        cache_with(&file, &root, None);
        assert!(find_cached(&root, &file, 128).is_none());
    }
}
