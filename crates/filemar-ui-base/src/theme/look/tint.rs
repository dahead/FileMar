//! Colors a look measures once and every theme gives its hue to.

use crate::color::{Oklch, hex};
use crate::theme::{Palette, mix};
use gpui::{Bands, Rgba};

/// The strength of color the measured blues are taken against: an accent this strong gives its steps exactly.
const FULL_CHROMA: f32 = 0.165;
/// A theme's surfaces give a gray their hue from this strength on; below, the measured gray stays as it is.
const TINTED_FROM: f32 = 0.012;

/// Lightness, strength (of the accent's own) and turn of the hue in degrees of a step of the accent color.
pub(super) type Step = (f32, f32, f32);

/// The measured gray `day` (`night` in dark themes) in the hue of `ground`.
pub(super) fn gray(p: &Palette, ground: Rgba, day: u32, night: u32) -> Rgba {
    let gray = Oklch::of(hex(p.brightness.dark_or(night, day)));
    let tint = Oklch::of(ground);
    if tint.chroma < TINTED_FROM {
        return gray.to_rgba();
    }
    Oklch { lightness: gray.lightness, ..tint }.to_rgba()
}

/// An even slope between two colors.
pub(super) fn slope(top: Rgba, bottom: Rgba) -> Bands {
    let middle = mix(top, bottom, 0.5);
    Bands::with_step([top.into(), middle.into()], 0.5, [middle.into(), bottom.into()])
}

/// The accent color at `step`.
pub(super) fn accent(p: &Palette, (lightness, strength, turn): Step) -> Rgba {
    let accent = Oklch::of(p.accent);
    let share = (accent.chroma / FULL_CHROMA).min(1.15);
    Oklch { lightness, chroma: strength * share, hue: accent.hue + turn.to_radians() }.to_rgba()
}
