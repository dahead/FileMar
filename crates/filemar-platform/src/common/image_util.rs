//! Pixel helpers shared by the icon and thumbnail code of both platforms.

use crate::types::Image;

/// Converts a decoded image, scaling it down so the longer side is at most `max` px (never up).
pub(crate) fn from_dynamic(img: image::DynamicImage, max: u32) -> Image {
    let (w, h) = (img.width(), img.height());
    let img = if w > max || h > max { img.thumbnail(max, max) } else { img };
    let rgba = img.into_rgba8();
    Image { width: rgba.width(), height: rgba.height(), rgba: rgba.into_raw() }
}

/// Decodes PNG or other image bytes.
pub fn decode(bytes: &[u8], max: u32) -> Option<Image> {
    image::load_from_memory(bytes).ok().map(|img| from_dynamic(img, max))
}
