//! Color values in the UI: GPUI colors from `0xRRGGBB` constants and from core's [`Rgb`], the opaque `0xFFRRGGBB`
//! pixels of the software-drawn views, the brightness of a ground, and the ink that reads on a fill. Every
//! conversion between these forms is here.

use filemar_core::folder_colors::Rgb;
use gpui::Rgba;

/// The red of the window's close button and of the "unreachable" marks; the same in every theme.
pub const SIGNAL_RED: Rgba = hex(0xC42B1C);

/// The dark ink of [`RgbaExt::text_on`].
const DARK_INK: Rgba = hex(0x1A1A1A);

/// Fills brighter than this (by [`RgbaExt::luma`]) get dark ink, the others white.
const LIGHT_FILL: f32 = 0.6;

/// The alpha byte of an opaque pixel.
const OPAQUE: u32 = 0xFF00_0000;

/// `0xRRGGBB` as an opaque GPUI color (const, so theme tables stay constants).
pub const fn hex(rgb: u32) -> Rgba {
    hex_alpha(rgb, 1.0)
}

/// `0xRRGGBB` with alpha `a` as a GPUI color.
pub const fn hex_alpha(rgb: u32, a: f32) -> Rgba {
    Rgba { r: unit((rgb >> 16) as u8), g: unit((rgb >> 8) as u8), b: unit(rgb as u8), a }
}

/// A color of an 8-bit RGBA image (bytes red, green, blue, alpha) as a GPUI color.
pub const fn from_rgba8([r, g, b, a]: [u8; 4]) -> Rgba {
    Rgba { r: unit(r), g: unit(g), b: unit(b), a: unit(a) }
}

const fn unit(channel: u8) -> f32 {
    channel as f32 / 255.0
}

fn byte(unit: f32) -> u8 {
    (unit.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// An opaque pixel `0xFFRRGGBB` of the software-drawn views from its channels.
pub const fn pixel([r, g, b]: [u8; 3]) -> u32 {
    OPAQUE | (r as u32) << 16 | (g as u32) << 8 | b as u32
}

/// The channels (red, green, blue) of a pixel `0xAARRGGBB`.
pub const fn pixel_channels(p: u32) -> [u8; 3] {
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

/// `p` made opaque: for pixel math that works on the color bytes alone.
pub const fn opaque(p: u32) -> u32 {
    p | OPAQUE
}

/// Core's [`Rgb`] in the UI's forms.
pub trait RgbExt {
    fn to_rgba(self) -> Rgba;
    /// As an opaque pixel `0xFFRRGGBB`.
    fn to_pixel(self) -> u32;
}

impl RgbExt for Rgb {
    fn to_rgba(self) -> Rgba {
        Rgba { r: unit(self.0), g: unit(self.1), b: unit(self.2), a: 1.0 }
    }

    fn to_pixel(self) -> u32 {
        pixel([self.0, self.1, self.2])
    }
}

/// Rules on a GPUI color.
pub trait RgbaExt {
    /// Perceived brightness, 0 (black) to 1 (white).
    fn luma(self) -> f32;
    /// Text color that reads on this fill: dark ink on light fills, white on the others.
    fn text_on(self) -> Rgba;
    /// As an opaque pixel `0xFFRRGGBB` (alpha dropped).
    fn to_pixel(self) -> u32;
}

impl RgbaExt for Rgba {
    fn luma(self) -> f32 {
        0.299 * self.r + 0.587 * self.g + 0.114 * self.b
    }

    fn text_on(self) -> Rgba {
        if self.luma() > LIGHT_FILL { DARK_INK } else { gpui::white().into() }
    }

    fn to_pixel(self) -> u32 {
        pixel([byte(self.r), byte(self.g), byte(self.b)])
    }
}

/// Whether a palette (or a ground) is light or dark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brightness {
    Light,
    Dark,
}

impl Brightness {
    /// `on_dark` for a dark ground, else `on_light`.
    pub fn dark_or<T>(self, on_dark: T, on_light: T) -> T {
        match self {
            Brightness::Dark => on_dark,
            Brightness::Light => on_light,
        }
    }
}
