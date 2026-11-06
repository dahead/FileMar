//! Pixel helpers shared by the icon and thumbnail code of both platforms.

use crate::Image;

/// Converts BGRA rows (Windows DIBs) to RGBA in place. `premultiplied`: undo premultiplied alpha.
pub fn bgra_to_rgba(pixels: &mut [u8], premultiplied: bool) {
    for p in pixels.as_chunks_mut::<4>().0.iter_mut() {
        p.swap(0, 2);
        if premultiplied && p[3] != 0 && p[3] != 255 {
            let a = p[3] as u32;
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}

/// Bitmaps without an alpha channel arrive with alpha 0 everywhere: make them opaque.
pub fn fix_missing_alpha(pixels: &mut [u8]) {
    if pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
        pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
    }
}

/// Converts a decoded image, scaling it down so the longer side is at most `max` px (never up).
pub fn from_dynamic(img: image::DynamicImage, max: u32) -> Image {
    let (w, h) = (img.width(), img.height());
    let img = if w > max || h > max { img.thumbnail(max, max) } else { img };
    let rgba = img.into_rgba8();
    Image { width: rgba.width(), height: rgba.height(), rgba: rgba.into_raw() }
}

/// Decodes PNG or other image bytes.
pub fn decode(bytes: &[u8], max: u32) -> Option<Image> {
    image::load_from_memory(bytes).ok().map(|img| from_dynamic(img, max))
}

/// Writes RGBA pixels as a PNG file (theme screenshots).
pub fn save_png(path: &std::path::Path, width: u32, height: u32, rgba: Vec<u8>) -> std::io::Result<()> {
    let image = image::RgbaImage::from_raw(width, height, rgba)
        .ok_or_else(|| std::io::Error::other("pixel buffer does not match the size"))?;
    image.save_with_format(path, image::ImageFormat::Png).map_err(std::io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bgra_conversion_and_unpremultiply() {
        let mut px = [10, 20, 30, 255, 0, 0, 64, 128];
        bgra_to_rgba(&mut px, true);
        assert_eq!(px, [30, 20, 10, 255, 128, 0, 0, 128]);
    }

    #[test]
    fn missing_alpha_becomes_opaque() {
        let mut px = [1, 2, 3, 0, 4, 5, 6, 0];
        fix_missing_alpha(&mut px);
        assert_eq!(px[3], 255);
        assert_eq!(px[7], 255);
    }

    #[test]
    fn scales_down_only() {
        let big = image::DynamicImage::new_rgba8(400, 200);
        let small = from_dynamic(big, 100);
        assert_eq!((small.width, small.height), (100, 50));
        let tiny = from_dynamic(image::DynamicImage::new_rgba8(20, 10), 100);
        assert_eq!((tiny.width, tiny.height), (20, 10));
    }
}
