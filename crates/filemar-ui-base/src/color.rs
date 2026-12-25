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
    /// The contrast to `ground`, 1 (none) to 21 (black on white), as WCAG measures it.
    fn contrast(self, ground: Rgba) -> f32;
    /// This ink, moved towards black or white only as far as it takes for `contrast` to `ground`.
    fn legible_on(self, ground: Rgba, contrast: f32) -> Rgba;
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

    fn contrast(self, ground: Rgba) -> f32 {
        let linear = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        let light = |c: Rgba| 0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b) + 0.05;
        let (a, b) = (light(self), light(ground));
        a.max(b) / a.min(b)
    }

    fn legible_on(self, ground: Rgba, contrast: f32) -> Rgba {
        /// In how many steps the ink moves.
        const STEPS: u8 = 20;
        let end = if self.luma() > ground.luma() { 1.0 } else { 0.0 };
        let moved = |step: u8| {
            let share = f32::from(step) / f32::from(STEPS);
            let towards = |v: f32| v + (end - v) * share;
            Rgba { r: towards(self.r), g: towards(self.g), b: towards(self.b), a: self.a }
        };
        (0..=STEPS).map(moved).find(|ink| ink.contrast(ground) >= contrast).unwrap_or_else(|| moved(STEPS))
    }
}

/// A color as the eye sorts it (Oklab in polar form): the same lightness looks equally light in every hue, so a
/// skin can keep its steps of light and take hue and strength from a theme.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Oklch {
    /// 0 (black) to 1 (white).
    pub lightness: f32,
    /// Strength of the color, 0 (gray) to about 0.3.
    pub chroma: f32,
    /// In radians.
    pub hue: f32,
}

impl Oklch {
    pub fn of(color: Rgba) -> Oklch {
        let linear = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        let (r, g, b) = (linear(color.r), linear(color.g), linear(color.b));
        let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
        let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
        let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
        let a = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
        let b = 0.025_904_038 * l + 0.782_771_77 * m - 0.808_675_77 * s;
        Oklch { lightness: 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s, chroma: a.hypot(b), hue: b.atan2(a) }
    }

    /// The opaque color; one the screen cannot show loses strength, not lightness or hue.
    pub fn to_rgba(self) -> Rgba {
        /// How often the strength is halved at most to find one the screen can show.
        const STEPS: u32 = 8;
        let (mut shown, mut step) = (self.chroma, self.chroma);
        for _ in 0..STEPS {
            step /= 2.0;
            shown += if (Oklch { chroma: shown, ..self }).is_on_screen() { step } else { -step };
        }
        let chroma = if self.is_on_screen() { self.chroma } else { (shown - step).max(0.0) };
        let encoded = |v: f32| {
            let v = v.clamp(0.0, 1.0);
            if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
        };
        let [r, g, b] = Oklch { chroma, ..self }.linear().map(encoded);
        Rgba { r, g, b, a: 1.0 }
    }

    fn is_on_screen(self) -> bool {
        self.linear().iter().all(|v| (-0.001..=1.001).contains(v))
    }

    fn linear(self) -> [f32; 3] {
        let (a, b) = (self.chroma * self.hue.cos(), self.chroma * self.hue.sin());
        let l = (self.lightness + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
        let m = (self.lightness - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
        let s = (self.lightness - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
        [
            4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
            -1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s,
            -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
        ]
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
