//! Sizes, durations and colors of the timeline view (`list/timeline`): a skyline under a clear night sky, standing on
//! the ground that holds the axis labels. The colors come from the palette (a dark theme gets a night sky with stars, a
//! light one a pale day sky); the classes of the segments keep their hues in soft, star-like tints, while folders have
//! Explorer's folder yellow.

use super::{Palette, mix};
use gpui::{Rgba, hsla};

/// Distance between two towers along the axis where nothing else decides it, and the range the wheel zooms it in
/// (beyond it the next finer or coarser unit takes over).
pub const PITCH: f32 = 22.0;
pub const PITCH_MIN: f32 = 5.0;
pub const PITCH_MAX: f32 = 90.0;
/// The least pitch the automatic unit spreads its towers at: a finer unit needing less does not fit the view.
pub const PITCH_COMFORT: f32 = 14.0;
/// A tower's width as a share of the pitch, and its least width.
pub const BAR_SHARE: f32 = 0.58;
pub const BAR_MIN: f32 = 2.0;
/// Extra space where empty units are skipped, as a share of the pitch.
pub const JUMP_SHARE: f32 = 0.7;
/// Space before the first and after the last tower.
pub const LANE_PAD: f32 = 48.0;
/// Room for the axis labels below the axis (horizontal view, without the scroll bar) and left of it (vertical).
pub const LABEL_ROOM: f32 = 56.0;
pub const LABEL_ROOM_VERTICAL: f32 = 170.0;
/// Space above the tallest tower.
pub const TOP_PAD: f32 = 32.0;
/// Height of one unit (a file) at most, and of a tower with items at least.
pub const UNIT_MAX: f32 = 16.0;
pub const TOWER_MIN: f32 = 3.0;
/// Units of a file: one, plus one per doubling of its size in steps of `SIZE_STEP` bytes (4 KB: 2, 1 MB: 9,
/// 1 GB: 19), so sizes from bytes to gigabytes all show. A folder: one, plus `FOLDER_UNITS` per doubling of its
/// entry count (10 entries: 6, 100: 11).
pub const SIZE_STEP: f64 = 4096.0;
pub const FOLDER_UNITS: f32 = 1.5;
/// A tower cut at the reference height fades out over this many pixels at its top.
pub const CUT_FADE: f32 = 28.0;
/// The mark above a cut tower whose fade hides a selected item or the keyboard's item: its distance from the tower
/// and its height.
pub const HIDDEN_GAP: f32 = 2.0;
pub const HIDDEN_MARK: f32 = 3.0;
/// The hovered segment: the strength of the light over it and the width of its outline.
pub const HOVER_LIGHT: f32 = 0.4;
pub const HOVER_LINE: f32 = 1.0;
/// Segments at least this tall show the gap between them; smaller ones melt into their class's run.
pub const SEGMENT_MIN: f32 = 3.0;
/// Stars per million square pixels of sky, and how much slower than the skyline they move (depth).
pub const STARS_PER_MPX: f32 = 260.0;
pub const STAR_PARALLAX: f32 = 0.12;
/// Axis labels: least space between two, and the distance of the first row from the axis.
pub const LABEL_GAP: f32 = 12.0;
pub const LABEL_OFFSET: f32 = 8.0;
/// Distance of the coarser unit's labels (vertical view) and of the tallest tower (vertical view) from the edges.
pub const MARGIN: f32 = 10.0;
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
/// A hovered tower's glow fades in.
pub const GLOW: f32 = 0.12;
/// Pointer movement (pixels) after which a press drags instead of clicking.
pub const DRAG_THRESHOLD: f32 = 4.0;
/// Width of the rename field next to a segment.
pub const RENAME_WIDTH: f32 = 240.0;
/// Folders whose entries are counted at most.
pub const SCAN_FOLDERS: usize = 2000;

/// Semantic zoom: towers at least this wide (only near the largest pitch) show the content of their segments, a
/// segment with room for an icon of `DETAIL_ICON` inside `DETAIL_PAD` its icon and, where at least `DETAIL_NAME_MIN`
/// is left beside or below it, its name; images and videos at least `DETAIL_THUMB_MIN` on both sides fill it with
/// their thumbnail, asked for in the smallest of `DETAIL_THUMB_SIZES` that covers it (few sizes in the cache).
pub const DETAIL_BAR: f32 = 34.0;
pub const DETAIL_PAD: f32 = 3.0;
pub const DETAIL_ICON: f32 = 16.0;
pub const DETAIL_GAP: f32 = 4.0;
pub const DETAIL_NAME_MIN: f32 = 24.0;
pub const DETAIL_THUMB_MIN: f32 = 24.0;
pub const DETAIL_THUMB_SIZES: [f32; 5] = [32.0, 48.0, 64.0, 96.0, 128.0];
/// The plaque on the ground that sums up the hovered tower or axis label: its padding, corner radius and the space
/// between its parts.
pub const PLAQUE_PAD_X: f32 = 8.0;
pub const PLAQUE_PAD_Y: f32 = 3.0;
pub const PLAQUE_RADIUS: f32 = 4.0;
/// Changes the watcher reports while the timeline is shown: a new segment grows into its tower with a spark, a
/// deleted one crumbles to the ground, one moved into a folder of the shown folder flies there as a light point.
/// Durations, the pieces a segment crumbles into (columns, rows at most) and the changes of one batch shown at most.
pub const LIVE_GROW: f32 = 0.45;
pub const LIVE_SPARK: f32 = 0.35;
pub const LIVE_CRUMBLE: f32 = 0.6;
pub const LIVE_FLIGHT: f32 = 0.55;
pub const LIVE_PIECES: (u32, u32) = (3, 6);
pub const LIVE_MAX: usize = 48;
/// A drop onto a folder segment counts as the target of items leaving the folder this long (seconds).
pub const LIVE_DROP_HINT: f64 = 5.0;

/// The spotlight (Alt+hover: every item of the hovered kind; type-ahead: every name starting with the typed text):
/// how strongly the lit segments brighten and the others fade into the sky, and how long the light takes to come
/// and go.
pub const SPOT_LIGHT: f32 = 0.45;
pub const SPOT_DIM: f32 = 0.62;
pub const SPOT_FADE: f32 = 0.2;

/// Class rank of a folder (the bottom of a tower); files follow in the order of `FileClass::ALL`, plus one.
pub const FOLDER_RANK: u8 = 0;
/// A folder segment's tab: its height at most and as a share of the segment's height, its width as a share of the
/// tower's, and the least tower width that shows it.
pub const FOLDER_TAB: f32 = 4.0;
pub const FOLDER_TAB_SHARE: f32 = 0.3;
pub const FOLDER_TAB_WIDTH: f32 = 0.45;
pub const FOLDER_MIN_WIDTH: f32 = 6.0;

/// The timeline's colors for one palette.
pub struct SkyColors {
    pub sky_top: Rgba,
    pub sky_horizon: Rgba,
    /// Below the axis, behind the labels.
    pub ground: Rgba,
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
        let (sky_top, sky_horizon, ground, star) = if p.dark {
            let top = mix(p.content, night, 0.78);
            let horizon = mix(mix(p.content, night, 0.45), p.accent, 0.10);
            (top, horizon, mix(p.content, night, 0.85), white)
        } else {
            let top = mix(p.content, p.accent, 0.10);
            let horizon = mix(p.content, white, 0.5);
            (top, horizon, mix(p.content, p.accent, 0.06), mix(p.text, p.accent, 0.4))
        };
        SkyColors {
            sky_top,
            sky_horizon,
            ground,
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
        if rank == FOLDER_RANK {
            // Explorer's folder yellow, which no file class comes near.
            let light = if self.dark { 0.62 } else { 0.5 };
            return Rgba::from(hsla(0.115, 0.78, light, 1.0));
        }
        let (hue, sat): (f32, f32) = match rank {
            1 => (0.57, 0.5),  // code: ice blue
            2 => (0.14, 0.14), // documents: paper white
            3 => (0.46, 0.38), // images: pale teal
            4 => (0.95, 0.38), // audio: pale rose
            5 => (0.74, 0.36), // video: lavender
            6 => (0.03, 0.42), // archives: copper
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

    /// Text on a segment of color `under`: dark ink on the light tints, white on the deep ones.
    pub fn on_segment(&self, under: Rgba) -> Rgba {
        let luminance = 0.2126 * under.r + 0.7152 * under.g + 0.0722 * under.b;
        if luminance > 0.5 {
            Rgba { r: 0.07, g: 0.08, b: 0.11, a: 1.0 }
        } else {
            Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }
        }
    }

    /// The plaque on the ground: its fill and its outline.
    pub fn plaque(&self) -> (Rgba, Rgba) {
        (mix(self.ground, self.label_major, 0.10), mix(self.ground, self.axis, 0.45))
    }
}
