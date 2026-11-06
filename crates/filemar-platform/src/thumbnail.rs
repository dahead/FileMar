//! Own thumbnails for image files, used when the system has none (Linux without a cached thumbnail, Windows
//! when the shell cannot create one).

use crate::Image;
use crate::image_util::from_dynamic;
use std::path::Path;

/// Files above this size are not decoded for a thumbnail (too slow, too much memory).
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// Images above this pixel count are skipped for the same reason.
const MAX_PIXELS: u64 = 80_000_000;

/// Extensions (lowercase) the own decoder handles.
pub const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "jfif", "gif", "bmp", "webp", "ico", "tif", "tiff"];

pub fn is_image_ext(ext: &str) -> bool {
    IMAGE_EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(ext))
}

/// Decodes an image file and scales it to at most `size` px on the longer side. The file is opened and read once;
/// size and pixel limits are checked before the full decode.
pub fn image_thumbnail(path: &Path, size: u32) -> Option<Image> {
    let ext = path.extension()?.to_str()?;
    if !is_image_ext(ext) {
        return None;
    }
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    if len > MAX_FILE_BYTES {
        return None;
    }
    let mut data = Vec::with_capacity(len as usize);
    std::io::Read::read_to_end(&mut file, &mut data).ok()?;
    let reader = || image::ImageReader::new(std::io::Cursor::new(&data)).with_guessed_format().ok();
    let (w, h) = reader()?.into_dimensions().ok()?;
    if w as u64 * h as u64 > MAX_PIXELS {
        return None;
    }
    Some(from_dynamic(reader()?.decode().ok()?, size))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumbnail_of_png() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pic.png");
        image::RgbaImage::from_pixel(300, 150, image::Rgba([255, 0, 0, 255])).save(&file).unwrap();
        let thumb = image_thumbnail(&file, 64).unwrap();
        assert_eq!((thumb.width, thumb.height), (64, 32));
        assert_eq!(&thumb.rgba[..4], &[255, 0, 0, 255]);
    }

    #[test]
    fn no_thumbnail_for_other_files() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "text").unwrap();
        assert!(image_thumbnail(&file, 64).is_none());
        let broken = dir.path().join("broken.png");
        std::fs::write(&broken, "not a png").unwrap();
        assert!(image_thumbnail(&broken, 64).is_none());
    }
}
