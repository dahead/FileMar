//! What a canvas surface shows (API 0.9, [`crate::abi::canvas`]): display lists, transforms changed without a new
//! list, and the canvas's images.

use super::{Error, Host, check};
use crate::abi::{FmImage, FmStatus, FmStr};
use crate::canvas::DisplayList;
use crate::file::Image;

impl Host {
    /// What the canvas surface `surface` shows from now on, in the window `window` (its id) or in every window that
    /// shows it (`None`). Send a new list whenever the picture changes – an animation at its own pace: filemar
    /// paints only the newest.
    pub fn canvas_present(&self, surface: &str, window: Option<&str>, list: &DisplayList) -> Result<(), Error> {
        list.with_abi(|raw| {
            // SAFETY: valid table; the list with everything it points to and the strings live for the call.
            check(unsafe {
                (self.api.canvas_present)(self.api.host, FmStr::new(surface), FmStr::new(window.unwrap_or("")), raw)
            })
        })
    }

    /// Moves and scales the items of the transform `transform` of the shown list without a new list (pan and
    /// zoom): a point (x, y) of them is drawn at (x · scale + dx, y · scale + dy).
    pub fn canvas_transform(
        &self,
        surface: &str,
        window: Option<&str>,
        transform: &str,
        (dx, dy): (f32, f32),
        scale: f32,
    ) -> Result<(), Error> {
        // SAFETY: valid table; the strings are borrowed for the call.
        check(unsafe {
            (self.api.canvas_transform)(
                self.api.host,
                FmStr::new(surface),
                FmStr::new(window.unwrap_or("")),
                FmStr::new(transform),
                dx,
                dy,
                scale,
            )
        })
    }

    /// Hands over the image `id` of the canvas surface `surface`, replacing one of the same id (the lists showing
    /// it are painted again); `None` removes it. A plugin that renders with an engine of its own hands over each
    /// rendered frame this way and shows it with one [`crate::canvas::Image`] element of the canvas's size.
    pub fn canvas_image(&self, surface: &str, id: &str, image: Option<&Image>) -> Result<(), Error> {
        let raw = image.map(|image| FmImage {
            size: size_of::<FmImage>(),
            width: image.width,
            height: image.height,
            rgba: image.rgba.as_ptr(),
        });
        if let Some(image) = image
            && (image.width as usize) * (image.height as usize) * 4 != image.rgba.len()
        {
            return Err(Error(FmStatus::INVALID_ARGUMENT));
        }
        let data = raw.as_ref().map_or(std::ptr::null(), |r| r as *const FmImage);
        // SAFETY: valid table; the image and its pixels live for the call.
        check(unsafe { (self.api.canvas_image)(self.api.host, FmStr::new(surface), FmStr::new(id), data) })
    }
}
