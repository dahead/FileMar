//! Sizes, durations and colors of the timeline view (`list/timeline`): a skyline under a clear night sky that
//! mirrors itself in still water. The colors come from the palette (a dark theme gets a night sky with stars, a
//! light one a pale day sky); the classes of the segments keep their hues in soft, star-like tints.

use super::{Palette, mix};
use gpui::{Rgba, hsla};

/// Distance between two towers along the axis a folder starts with, and the range Ctrl+wheel zooms it in (beyond
/// it the next finer or coarser unit takes over).
pub const PITCH: f32 = 22.0;
pub const PITCH_MIN: f32 = 5.0;
pub const PITCH_MAX: f32 = 90.0;
/// A tower's width as a share of the pitch, and its least width.
pub const BAR_SHARE: f32 = 0.58;
pub const BAR_MIN: f32 = 2.0;
/// Extra space where empty units are skipped, as a share of the pitch.
pub const JUMP_SHARE: f32 = 0.7;
/// Space before the first and after the last tower.
pub const LANE_PAD: f32 = 48.0;
/// Share of the view the skyline takes (the rest is water with the reflection and the labels).
pub const SKY_SHARE: f32 = 0.64;
pub const SKY_SHARE_VERTICAL: f32 = 0.62;
/// Space above the tallest tower (the unit switch lives there).
pub const TOP_PAD: f32 = 56.0;
/// Height of one unit (a file) at most, and of a tower with items at least.
pub const UNIT_MAX: f32 = 16.0;
pub const TOWER_MIN: f32 = 3.0;
/// Units of a folder: one, plus one per this many entries, at most `FOLDER_CAP` (more gets the break mark).
pub const FOLDER_ENTRIES_PER_UNIT: f32 = 4.0;
pub const FOLDER_CAP: f32 = 12.0;
/// Segments at least this tall show the gap between them; smaller ones melt into their class's run.
pub const SEGMENT_MIN: f32 = 3.0;
/// The reflection's height as a share of the tower's, and the water's stripes (period and line width).
pub const REFLECTION: f32 = 0.55;
pub const STRIPE_PERIOD: f32 = 4.0;
pub const STRIPE_WIDTH: f32 = 1.0;
/// Stars per million square pixels of sky, and how much slower than the skyline they move (depth).
pub const STARS_PER_MPX: f32 = 260.0;
pub const STAR_PARALLAX: f32 = 0.12;
/// Axis labels: least space between two, and the distance of the first row from the axis.
pub const LABEL_GAP: f32 = 12.0;
pub const LABEL_OFFSET: f32 = 8.0;
/// The unit switch: height, padding of a segment, distance from the edges.
pub const SWITCH_HEIGHT: f32 = 28.0;
pub const SWITCH_PAD: f32 = 12.0;
pub const SWITCH_MARGIN: f32 = 10.0;
/// Zoom factor of one wheel notch or one Ctrl+Plus step, and the duration of its animation.
pub const ZOOM_STEP: f32 = 1.18;
pub const ZOOM_DURATION: f32 = 0.12;
/// The time travel when a folder, a unit or the view comes in: the flash, the light streaks, the lightning bolt and
/// the towers growing out of the horizon (each later the farther it stands from where the travel lands).
pub const FLASH: f32 = 0.34;
pub const STREAKS: f32 = 0.45;
pub const BOLT: f32 = 0.24;
pub const GROW: f32 = 0.5;
pub const GROW_STAGGER: f32 = 0.22;
/// The whole time travel (frames are asked for until it is over).
pub const TRAVEL: f32 = GROW + GROW_STAGGER;
/// Light streaks of the travel at most.
pub const STREAK_COUNT: usize = 48;
/// A hovered tower: its glow fades in, its reflection ripples for a moment.
pub const GLOW: f32 = 0.12;
pub const RIPPLE: f32 = 0.8;
pub const RIPPLE_AMPLITUDE: f32 = 3.0;
/// Pointer movement (pixels) after which a press drags instead of clicking.
pub const DRAG_THRESHOLD: f32 = 4.0;
/// Width of the rename field next to a segment.
pub const RENAME_WIDTH: f32 = 240.0;
/// Folders whose entries are counted at most.
pub const SCAN_FOLDERS: usize = 2000;

/// Class rank of a folder (the bottom of a tower); files follow in the order of `FileClass::ALL`, plus one.
pub const FOLDER_RANK: u8 = 0;

/// The timeline's colors for one palette.
pub struct SkyColors {
    pub sky_top: Rgba,
    pub sky_horizon: Rgba,
    pub sea_top: Rgba,
    pub sea_bottom: Rgba,
    pub star: Rgba,
    pub axis: Rgba,
    pub flash: Rgba,
    pub label: Rgba,
    pub label_major: Rgba,
    pub accent: Rgba,
    pub selected: Rgba,
    dark: bool,
}

impl SkyColors {
    pub fn new(p: &Palette) -> SkyColors {
        let white = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
        let night = Rgba { r: 0.012, g: 0.02, b: 0.055, a: 1.0 };
        let (sky_top, sky_horizon, sea_top, sea_bottom, star) = if p.dark {
            let top = mix(p.content, night, 0.78);
            let horizon = mix(mix(p.content, night, 0.45), p.accent, 0.10);
            (top, horizon, mix(top, p.accent, 0.05), mix(p.content, night, 0.9), white)
        } else {
            let top = mix(p.content, p.accent, 0.10);
            let horizon = mix(p.content, white, 0.5);
            (top, horizon, mix(p.content, p.accent, 0.05), mix(p.content, p.accent, 0.14), mix(p.text, p.accent, 0.4))
        };
        SkyColors {
            sky_top,
            sky_horizon,
            sea_top,
            sea_bottom,
            star,
            axis: if p.dark { mix(p.accent, white, 0.55) } else { mix(p.accent, p.text, 0.25) },
            flash: if p.dark { white } else { mix(p.accent, white, 0.85) },
            label: p.text_secondary,
            label_major: p.text,
            accent: p.accent,
            selected: if p.dark { mix(p.accent, white, 0.3) } else { p.accent },
            dark: p.dark,
        }
    }

    /// The color of a segment of class rank `rank` ([`FOLDER_RANK`], else a `FileClass` plus one).
    pub fn segment(&self, rank: u8) -> Rgba {
        // (hue, saturation): soft tints, like the colors of stars.
        let (hue, sat): (f32, f32) = match rank {
            FOLDER_RANK => (0.6, 0.16),
            1 => (0.57, 0.5),  // code: ice blue
            2 => (0.12, 0.42), // documents: warm white
            3 => (0.46, 0.38), // images: pale teal
            4 => (0.95, 0.38), // audio: pale rose
            5 => (0.74, 0.36), // video: lavender
            6 => (0.09, 0.55), // archives: amber
            7 => (0.64, 0.12), // binaries: steel
            _ => (0.0, 0.0),   // others: silver
        };
        let light = if self.dark { 0.78 } else { 0.42 };
        let sat = if self.dark { sat } else { (sat + 0.1).min(1.0) };
        Rgba::from(hsla(hue, sat, light, 1.0))
    }

    pub fn is_dark(&self) -> bool {
        self.dark
    }
}
