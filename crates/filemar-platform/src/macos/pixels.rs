//! Pictures of the system's (`CGImage`, `NSImage`) as filemar's own [`Image`]s.

use crate::types::Image;
use objc2_app_kit::NSImage;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo, CGImageByteOrderInfo,
};

const BYTES_PER_PIXEL: usize = 4;
const BITS_PER_CHANNEL: usize = 8;

/// `picture` with its longer side at most `max` px, never larger than it is.
pub(super) fn image(picture: &CGImage, max: u32) -> Option<Image> {
    let (width, height) = (CGImage::width(Some(picture)), CGImage::height(Some(picture)));
    let longer = width.max(height);
    if longer == 0 || max == 0 {
        return None;
    }
    let scale = (f64::from(max) / longer as f64).min(1.0);
    let scaled = |side: usize| ((side as f64 * scale).round() as usize).max(1);
    let (width, height) = (scaled(width), scaled(height));
    let mut rgba = vec![0u8; width * height * BYTES_PER_PIXEL];
    let colors = CGColorSpace::new_device_rgb()?;
    let format = CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrderInfo::Order32Big.0;
    // SAFETY: the buffer has `height` rows of the length given and outlives the context, which is dropped below.
    let context = unsafe {
        CGBitmapContextCreate(
            rgba.as_mut_ptr().cast(),
            width,
            height,
            BITS_PER_CHANNEL,
            width * BYTES_PER_PIXEL,
            Some(&colors),
            format,
        )
    }?;
    let all = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(width as f64, height as f64));
    CGContext::draw_image(Some(&context), all, Some(picture));
    drop(context);
    rgba.as_chunks_mut().0.iter_mut().for_each(straighten);
    Some(Image { width: u32::try_from(width).ok()?, height: u32::try_from(height).ok()?, rgba })
}

/// Takes the alpha out of the colors of a pixel, which the system multiplies in.
fn straighten(pixel: &mut [u8; BYTES_PER_PIXEL]) {
    let [colors @ .., alpha] = pixel;
    let alpha = u32::from(*alpha);
    if alpha == 0 || alpha == u32::from(u8::MAX) {
        return;
    }
    for color in colors {
        *color = u8::try_from(u32::from(*color) * u32::from(u8::MAX) / alpha).unwrap_or(u8::MAX);
    }
}

/// The icon `icon` at `size` px, from the drawing of it that fits best.
pub(super) fn icon(icon: &NSImage, size: u32) -> Option<Image> {
    let mut wanted = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(f64::from(size), f64::from(size)));
    // SAFETY: the rectangle is a live local, and there are no hints.
    let picture = unsafe { icon.CGImageForProposedRect_context_hints(&mut wanted, None, None) }?;
    image(&picture, size)
}
