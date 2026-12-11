//! Sizes and colors of the audio view.

use crate::model::Hue;
use gpui::{Rgba, hsla};

pub(crate) const WHITE: Rgba = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
pub(crate) const BLACK: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };

/// The longer side of the covers kept, in pixels: one size for every zoom step, so zooming decodes none again.
pub(crate) const COVER_PX: u32 = 320;

/// The upper and the lower color of a tile drawn in place of a cover, of hue `hue`: muted, so its text reads and
/// it does not outshine the pictures beside it.
pub(crate) fn drawn_cover(hue: Hue) -> (Rgba, Rgba) {
    (hsla(hue.turn(), 0.42, 0.36, 1.0).into(), hsla(hue.turn(), 0.48, 0.16, 1.0).into())
}

/// The title on a drawn tile, and the artist below it.
pub(crate) const DRAWN_TITLE: Rgba = WHITE;
pub(crate) const DRAWN_ARTIST: Rgba = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.72 };
/// The room between a drawn tile's title and its artist.
pub(crate) const DRAWN_GAP: f32 = 2.0;

/// The height of the band along a tile's lower edge that holds the waveform, and the part of a low tile's height
/// it takes at most.
pub(crate) const WAVE_BAND: f32 = 40.0;
pub(crate) const WAVE_BAND_MOST: f32 = 0.3;
/// The room above and below the waveform's highest bar in its band.
pub(crate) const WAVE_PAD: f32 = 5.0;
/// A bar's width and the gap to the next one.
pub(crate) const WAVE_BAR: f32 = 2.0;
pub(crate) const WAVE_GAP: f32 = 1.0;
/// The height of a bar of silence.
pub(crate) const WAVE_LEAST: f32 = 1.5;
/// How dark the band is behind the waveform.
pub(crate) const WAVE_SHADE: f32 = 0.78;
/// How far above the band its shade begins to fade in where no text stands above it.
pub(crate) const WAVE_FADE: f32 = 16.0;
/// The bars not played yet.
pub(crate) const WAVE_AHEAD: Rgba = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.38 };

/// The round button in the middle of a track's tile: its radius as a part of the tile's width, the least and the
/// most it is, and the dark disc under its sign.
pub(crate) const BUTTON_PART: f32 = 0.16;
pub(crate) const BUTTON_LEAST: f32 = 13.0;
pub(crate) const BUTTON_MOST: f32 = 26.0;
pub(crate) const BUTTON_DISC: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.6 };
