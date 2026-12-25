//! Colors a look measures once and every theme gives its hue to.

use super::State;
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

/// How far a blue `hue` turns towards the sky, in radians: a deep blue made pale looks violet, and Windows has
/// no violet in its blues. Other hues stay.
pub(super) fn sky_turn(hue: f32, lightness: f32) -> f32 {
    /// The blue that turns farthest, how far from it hues still turn, and the turn, in degrees.
    const BLUE: f32 = 258.0;
    const REACH: f32 = 40.0;
    const TURN: f32 = -22.0;
    /// The lightness from which on blues begin to turn, and where they turn in full.
    const PALE: (f32, f32) = (0.45, 0.75);
    let near = 1.0 - ((hue.to_degrees().rem_euclid(360.0) - BLUE).abs() / REACH).min(1.0);
    let pale = ((lightness - PALE.0) / (PALE.1 - PALE.0)).clamp(0.0, 1.0);
    // Flat around the middle, so that neighboring accents turn alike.
    (TURN * (near * 2.0).min(1.0) * pale).to_radians()
}

/// [`accent`] with its blues turned towards the sky.
pub(super) fn tone(p: &Palette, (lightness, strength, turn): Step) -> Rgba {
    accent(p, (lightness, strength, turn + sky_turn(Oklch::of(p.accent).hue, lightness).to_degrees()))
}

/// `step` on the ground of the files: as far from it in lightness as it would be from pure white (or the usual
/// black), so that it shows on tinted grounds too.
pub(super) fn settled(p: &Palette, (lightness, strength, turn): Step) -> Step {
    /// The lightness of the usual ground in dark themes.
    const NIGHT: f32 = 0.22;
    (lightness + Oklch::of(p.content).lightness - p.brightness.dark_or(NIGHT, 1.0), strength, turn)
}

/// The ground of a word's button on a popup menu: a trace of the text color.
pub(super) fn menu_button(state: State, p: &Palette) -> Rgba {
    let share = match state {
        State::Hovered | State::Pressed | State::ChosenHovered => 0.2,
        State::Rest | State::Chosen | State::Focused | State::Disabled => 0.08,
    };
    mix(p.popup, p.text, share)
}
