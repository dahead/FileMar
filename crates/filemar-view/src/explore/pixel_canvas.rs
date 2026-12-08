//! The small image a drawn world is painted into on the CPU, pixel by pixel, before the window shows it enlarged.

use gpui::RenderImage;
use std::sync::Arc;

/// An image of `w` × `h` pixels as `0xAARRGGBB`, row by row.
#[derive(Default)]
pub struct PixelCanvas {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
}

impl PixelCanvas {
    /// Gives the image the size `w` × `h`; returns whether that changed it (its pixels are cleared then).
    pub fn resize(&mut self, w: usize, h: usize) -> bool {
        if (self.w, self.h) == (w, h) {
            return false;
        }
        (self.w, self.h) = (w, h);
        self.px = vec![0; w * h];
        true
    }

    /// The image as BGRA bytes (little-endian `0xAARRGGBB`).
    fn bgra(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.px.len() * 4);
        for &p in &self.px {
            out.extend_from_slice(&p.to_le_bytes());
        }
        out
    }

    /// The image as the window paints it.
    pub fn image(&self) -> Arc<RenderImage> {
        let (w, h) = (self.w as u32, self.h as u32);
        let buffer = image::RgbaImage::from_raw(w, h, self.bgra()).unwrap_or_else(|| image::RgbaImage::new(w, h));
        Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(buffer)]))
    }
}
