//! Sizes and colors of the video view: tiles as dark as a cinema's wall in both themes, so the pictures stand out
//! and a plain tile's icon and name read the same everywhere.

use gpui::Rgba;

/// A tile without a picture, and what lies under a picture that does not cover its tile.
pub(crate) const TILE: Rgba = Rgba { r: 0.086, g: 0.086, b: 0.098, a: 1.0 };
/// The hairline that sets two plain tiles apart.
pub(crate) const TILE_EDGE: Rgba = Rgba { r: 0.16, g: 0.16, b: 0.18, a: 1.0 };
/// A plain tile's name.
pub(crate) const TEXT: Rgba = Rgba { r: 0.86, g: 0.86, b: 0.88, a: 1.0 };
/// The veil over a hovered plain tile.
pub(crate) const HOVER: Rgba = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.06 };

/// The longer side of the thumbnails asked for, in pixels: one size for every zoom step, so zooming asks for none
/// again.
pub(crate) const THUMB_PX: u32 = 512;
/// A plain tile's icon in points, and the smaller one of tiles too low for it.
pub(crate) const ICON: f32 = 48.0;
pub(crate) const ICON_SMALL: f32 = 32.0;
/// The tile height from which the larger icon is used.
pub(crate) const ICON_FROM: f32 = 130.0;
/// The room between a plain tile's icon and its name.
pub(crate) const NAME_GAP: f32 = 8.0;
