//! The pixel art shared by the drawn worlds (the first-person view and the platformer): textures as `0xAARRGGBB`
//! pixels ([`Tex`], alpha 0: see-through), the color math the procedures draw with, and the file classes' art index.

use filemar_fs::tree::FileClass;
use filemar_ui_base::color::{opaque, pixel, pixel_channels};

/// The color the tagger's stripe and the marker get from the theme's accent (replaced when drawing).
pub const ACCENT_KEY: u32 = 0xFF00FF01;

pub struct Tex {
    pub px: Vec<u32>,
    pub w: usize,
    pub h: usize,
}

impl Tex {
    /// The pixel at `(u, v)` in 0..1.
    #[inline]
    pub fn at(&self, u: f32, v: f32) -> u32 {
        let x = ((u * self.w as f32) as usize).min(self.w - 1);
        let y = ((v * self.h as f32) as usize).min(self.h - 1);
        self.px[y * self.w + x]
    }
}

/// The art index of a file class (its sprite, its picture in the platformer).
pub fn class_index(c: FileClass) -> usize {
    match c {
        FileClass::Document => 0,
        FileClass::Code => 1,
        FileClass::Image => 2,
        FileClass::Audio => 3,
        FileClass::Video => 4,
        FileClass::Archive => 5,
        FileClass::Binary => 6,
        FileClass::Other => 7,
    }
}

/// A value 0..1 that looks random but is the same for the same arguments.
pub fn noise(x: usize, y: usize, seed: u32) -> f32 {
    let mut h =
        (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFFFF) as f32 / 65535.0
}

/// `rgb` with each channel times `f`.
pub fn scale(rgb: u32, f: f32) -> u32 {
    pixel(pixel_channels(rgb).map(|c| (f32::from(c) * f).clamp(0.0, 255.0) as u8))
}

/// `rgb` with each channel times `f / 256` (integer math, for the per-pixel passes).
#[inline]
pub fn shade(rgb: u32, f: u32) -> u32 {
    let rb = (((rgb & 0x00FF_00FF) * f) >> 8) & 0x00FF_00FF;
    let g = (((rgb & 0x0000_FF00) * f) >> 8) & 0x0000_FF00;
    opaque(rb | g)
}

/// `a` mixed towards `b` by `t`.
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let (a, b) = (pixel_channels(a), pixel_channels(b));
    pixel(std::array::from_fn(|k| {
        let (x, y) = (f32::from(a[k]), f32::from(b[k]));
        (x + (y - x) * t).clamp(0.0, 255.0) as u8
    }))
}
