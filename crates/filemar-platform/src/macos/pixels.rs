//! Pictures of the system's (`CGImage`, `NSImage`) as filemar's own [`Image`]s, and the other way round.

use crate::types::Image;
use objc2::AnyThread;
use objc2::rc::Retained;
use objc2_app_kit::NSImage;
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapContextCreateImage, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo,
    CGImageByteOrderInfo,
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
    // SAFETY: the buffer outlives the context, which is dropped below.
    let context = unsafe { context(&mut rgba, width, height) }?;
    let all = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(width as f64, height as f64));
    CGContext::draw_image(Some(&context), all, Some(picture));
    drop(context);
    rgba.as_chunks_mut().0.iter_mut().for_each(straighten);
    Some(Image { width: u32::try_from(width).ok()?, height: u32::try_from(height).ok()?, rgba })
}

/// A drawing context over `rgba`, whose colors have the alpha multiplied in; `None` when the buffer is no picture of
/// `width` × `height`.
///
/// # Safety
/// `rgba` must outlive the context, which draws into it.
unsafe fn context(rgba: &mut [u8], width: usize, height: usize) -> Option<CFRetained<CGContext>> {
    let row = width.checked_mul(BYTES_PER_PIXEL)?;
    if row.checked_mul(height)? != rgba.len() {
        return None;
    }
    let colors = CGColorSpace::new_device_rgb()?;
    let format = CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrderInfo::Order32Big.0;
    let start = rgba.as_mut_ptr().cast();
    // SAFETY: the buffer has `height` rows of the length given, and the caller keeps it.
    unsafe { CGBitmapContextCreate(start, width, height, BITS_PER_CHANNEL, row, Some(&colors), format) }
}

/// `image` as the system's own picture, shown with its longer side at `points`.
pub(super) fn native(image: &Image, points: f64) -> Option<Retained<NSImage>> {
    let (width, height) = (usize::try_from(image.width).ok()?, usize::try_from(image.height).ok()?);
    let mut rgba = image.rgba.clone();
    rgba.as_chunks_mut().0.iter_mut().for_each(multiply);
    // SAFETY: the buffer lives until the end of this function; the picture made of the context is a copy.
    let context = unsafe { context(&mut rgba, width, height) }?;
    let picture = CGBitmapContextCreateImage(Some(&context))?;
    let scale = points / f64::from(image.width.max(image.height));
    let size = CGSize::new(f64::from(image.width) * scale, f64::from(image.height) * scale);
    Some(NSImage::initWithCGImage_size(NSImage::alloc(), &picture, size))
}

/// Multiplies the alpha into the colors of a pixel, as the system wants them.
fn multiply(pixel: &mut [u8; BYTES_PER_PIXEL]) {
    let [colors @ .., alpha] = pixel;
    for color in colors {
        *color = u8::try_from(u32::from(*color) * u32::from(*alpha) / u32::from(u8::MAX)).unwrap_or(u8::MAX);
    }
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
