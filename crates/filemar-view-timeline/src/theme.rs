//! Sizes, durations and colors of the timeline view (this crate): a skyline under a clear night sky, standing on
//! the ground that holds the axis labels. The colors come from the palette (a dark theme gets a night sky with stars, a
//! light one a pale day sky); the classes of the segments keep their hues in soft, star-like tints, while folders have
//! Explorer's folder yellow.

use filemar_ui_base::theme::{Palette, mix};
use gpui::{Rgba, hsla};
use std::time::Duration;

/// Distance between two towers along the axis where nothing else decides it, and the range the wheel zooms it in
/// (beyond it the next finer or coarser unit takes over).
pub(crate) const PITCH: f32 = 22.0;
pub(crate) const PITCH_MIN: f32 = 5.0;
pub(crate) const PITCH_MAX: f32 = 90.0;
/// The least pitch the automatic unit spreads its towers at: a finer unit needing less does not fit the view.
pub(crate) const PITCH_COMFORT: f32 = 14.0;
/// A tower's width as a share of the pitch, and its least width.
pub(crate) const BAR_SHARE: f32 = 0.58;
pub(crate) const BAR_MIN: f32 = 2.0;
/// Extra space where empty units are skipped, as a share of the pitch.
pub(crate) const JUMP_SHARE: f32 = 0.7;
/// Space before the first and after the last tower.
pub(crate) const LANE_PAD: f32 = 48.0;
/// Room for the axis labels below the axis (horizontal view, without the scroll bar) and left of it (vertical).
pub(crate) const LABEL_ROOM: f32 = 56.0;
pub(crate) const LABEL_ROOM_VERTICAL: f32 = 170.0;
/// Space above the tallest tower.
pub(crate) const TOP_PAD: f32 = 32.0;
/// Height of one unit (a file) at most, and of a tower with items at least.
pub(crate) const UNIT_MAX: f32 = 16.0;
pub(crate) const TOWER_MIN: f32 = 3.0;
/// Units of a file: one, plus one per doubling of its size in steps of `SIZE_STEP` bytes (4 KB: 2, 1 MB: 9,
/// 1 GB: 19), so sizes from bytes to gigabytes all show. A folder: one, plus `FOLDER_UNITS` per doubling of its
/// entry count (10 entries: 6, 100: 11).
pub(crate) const SIZE_STEP: f64 = 4096.0;
pub(crate) const FOLDER_UNITS: f32 = 1.5;
/// A tower cut at the reference height fades out over this many pixels at its top.
pub(crate) const CUT_FADE: f32 = 28.0;
/// The mark above a cut tower whose fade hides a selected item or the keyboard's item: its distance from the tower
/// and its height.
pub(crate) const HIDDEN_GAP: f32 = 2.0;
pub(crate) const HIDDEN_MARK: f32 = 3.0;
/// The hovered segment: the strength of the light over it and the width of its outline.
pub(crate) const HOVER_LIGHT: f32 = 0.4;
pub(crate) const HOVER_LINE: f32 = 1.0;
/// Segments at least this tall show the gap between them; smaller ones melt into their class's run.
pub(crate) const SEGMENT_MIN: f32 = 3.0;
/// Stars per million square pixels of sky, and how much slower than the skyline they move (depth).
pub(crate) const STARS_PER_MPX: f32 = 260.0;
pub(crate) const STAR_PARALLAX: f32 = 0.12;
/// Axis labels: least space between two, and the distance of the first row from the axis.
pub(crate) const LABEL_GAP: f32 = 12.0;
pub(crate) const LABEL_OFFSET: f32 = 8.0;
/// Distance of the coarser unit's labels (vertical view) and of the tallest tower (vertical view) from the edges.
pub(crate) const MARGIN: f32 = 10.0;
/// Zoom factor of one wheel notch or one Ctrl+Plus step, and the duration of its animation.
pub(crate) const ZOOM_STEP: f32 = 1.18;
pub(crate) const ZOOM_DURATION: Duration = Duration::from_millis(120);
/// The time travel when a folder, a unit or the view comes in: the flash, the light streaks and the towers growing out of the horizon (each later the farther it stands from where the travel lands).
pub(crate) const FLASH: f32 = 0.34;
pub(crate) const STREAKS: f32 = 0.45;
pub(crate) const GROW: f32 = 0.5;
pub(crate) const GROW_STAGGER: f32 = 0.22;
/// The whole time travel (frames are asked for until it is over).
pub(crate) const TRAVEL: f32 = GROW + GROW_STAGGER;
/// Light streaks of the travel at most.
pub(crate) const STREAK_COUNT: usize = 48;
/// A hovered tower's glow fades in.
pub(crate) const GLOW: Duration = Duration::from_millis(120);
/// Pointer movement (pixels) after which a press drags instead of clicking.
pub(crate) const DRAG_THRESHOLD: f32 = 4.0;
/// Width of the rename field next to a segment.
pub(crate) const RENAME_WIDTH: f32 = 240.0;
/// Folders whose entries are counted at most.
pub(crate) const SCAN_FOLDERS: usize = 2000;

/// Semantic zoom: towers at least this wide (only near the largest pitch) show the content of their segments, a
/// segment with room for an icon of `DETAIL_ICON` inside `DETAIL_PAD` its icon and, where at least `DETAIL_NAME_MIN`
/// is left beside or below it, its name; images and videos at least `DETAIL_THUMB_MIN` on both sides fill it with
/// their thumbnail, asked for in the smallest of `DETAIL_THUMB_SIZES` that covers it (few sizes in the cache).
pub(crate) const DETAIL_BAR: f32 = 34.0;
pub(crate) const DETAIL_PAD: f32 = 3.0;
pub(crate) const DETAIL_ICON: f32 = 16.0;
pub(crate) const DETAIL_GAP: f32 = 4.0;
pub(crate) const DETAIL_NAME_MIN: f32 = 24.0;
pub(crate) const DETAIL_THUMB_MIN: f32 = 24.0;
pub(crate) const DETAIL_THUMB_SIZES: [f32; 5] = [32.0, 48.0, 64.0, 96.0, 128.0];
/// The plaque on the ground that sums up the hovered tower or axis label: its padding, corner radius and the space
/// between its parts.
pub(crate) const PLAQUE_PAD_X: f32 = 8.0;
pub(crate) const PLAQUE_PAD_Y: f32 = 3.0;
pub(crate) const PLAQUE_RADIUS: f32 = 4.0;
/// Changes the watcher reports while the timeline is shown: a new segment grows into its tower with a spark, a
/// deleted one crumbles to the ground, one moved into a folder of the shown folder flies there as a light point.
/// Durations, the pieces a segment crumbles into (columns, rows at most) and the changes of one batch shown at most.
pub(crate) const LIVE_GROW: f32 = 0.45;
pub(crate) const LIVE_SPARK: f32 = 0.35;
pub(crate) const LIVE_CRUMBLE: f32 = 0.6;
pub(crate) const LIVE_FLIGHT: f32 = 0.55;
pub(crate) const LIVE_PIECES: (u32, u32) = (3, 6);
pub(crate) const LIVE_MAX: usize = 48;
/// A drop onto a folder segment counts as the target of items leaving the folder this long (seconds).
pub(crate) const LIVE_DROP_HINT: f64 = 5.0;

/// The spotlight (Alt+hover: every item of the hovered kind; type-ahead: every name starting with the typed text):
/// how strongly the lit segments brighten and the others fade into the sky, and how long the light takes to come
/// and go.
pub(crate) const SPOT_LIGHT: f32 = 0.45;
pub(crate) const SPOT_DIM: f32 = 0.62;
pub(crate) const SPOT_FADE: Duration = Duration::from_millis(200);

/// Lit windows: a file changed within this time gets a warm window in its segment, as wide as this share of the
/// tower (between the least and the most width), and in a dark theme a faint halo of this width around it.
pub(crate) const RECENT: Duration = Duration::from_secs(86_400);
pub(crate) const WINDOW_SHARE: f32 = 0.34;
pub(crate) const WINDOW_MIN: f32 = 1.5;
pub(crate) const WINDOW_MAX: f32 = 7.0;
pub(crate) const WINDOW_HALO: f32 = 1.5;

/// Pixels on either side of the axis where the dots of a jump over empty units take the pointer (its tooltip).
pub(crate) const GAP_HOT: f32 = 7.0;

/// The camera glide: a jump along the axis farther than this share of the view glides (seconds), with light
/// streaks this strong (the time travel's are 1).
pub(crate) const GLIDE_FAR: f32 = 0.6;
pub(crate) const GLIDE: Duration = Duration::from_millis(420);
pub(crate) const GLIDE_STREAKS: f32 = 0.5;

/// The sky by age: the dawn glow on the newest side reaches this share of the sky up from the horizon, the sky is
/// painted in this many slices along the view, and the stars fade by this share on the newest side.
pub(crate) const DAWN_REACH: f32 = 0.65;
pub(crate) const AGE_SLICES: usize = 48;
pub(crate) const STAR_DAWN_FADE: f32 = 0.6;

/// The backdrop of the coarser unit: the tallest group's silhouette is this share of the sky high, and it reaches
/// this share of the space between two towers beyond its group's first and last tower.
pub(crate) const BACKDROP_SHARE: f32 = 0.85;
pub(crate) const BACKDROP_SIDE: f32 = 0.25;

/// Class rank of a folder (the bottom of a tower); files follow in the order of `FileClass::ALL`, plus one.
pub(crate) const FOLDER_RANK: u8 = 0;
/// Class ranks with their own segment color: the folders and the eight file classes.
const SEGMENT_RANKS: usize = 9;
/// A folder segment's tab: its height at most and as a share of the segment's height, its width as a share of the
/// tower's, and the least tower width that shows it.
pub(crate) const FOLDER_TAB: f32 = 4.0;
pub(crate) const FOLDER_TAB_SHARE: f32 = 0.3;
pub(crate) const FOLDER_TAB_WIDTH: f32 = 0.45;
pub(crate) const FOLDER_MIN_WIDTH: f32 = 6.0;

/// The timeline's colors for one palette.
pub(crate) struct SkyColors {
    pub(crate) sky_top: Rgba,
    pub(crate) sky_horizon: Rgba,
    /// Below the axis, behind the labels.
    pub(crate) ground: Rgba,
    pub(crate) star: Rgba,
    pub(crate) axis: Rgba,
    pub(crate) flash: Rgba,
    pub(crate) label: Rgba,
    pub(crate) label_major: Rgba,
    pub(crate) accent: Rgba,
    pub(crate) selected: Rgba,
    /// A lit window of a recently changed file.
    pub(crate) window: Rgba,
    /// The ground under a weekend day or a night hour.
    pub(crate) ground_rest: Rgba,
    /// The dawn glow at the horizon on the newest side, and the deep night laid over the sky on the oldest (each
    /// with its full strength as alpha).
    pub(crate) dawn: Rgba,
    pub(crate) night: Rgba,
    /// The coarser unit's silhouettes behind the towers.
    pub(crate) backdrop: Rgba,
    /// Segments by class rank: [`FOLDER_RANK`], then each `FileClass` plus one.
    pub(crate) segments: [Rgba; SEGMENT_RANKS],
    /// Lit windows get a faint glow around them (on a night sky).
    pub(crate) halo: bool,
    /// How bright the stars are as a whole, the color of a time travel's light streaks, and the peak of the flash
    /// for a new folder.
    pub(crate) stars: f32,
    pub(crate) streak: Rgba,
    pub(crate) flash_strong: f32,
}

impl SkyColors {
    pub(crate) fn new(p: &Palette) -> SkyColors {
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
        let axis = if p.dark { mix(p.accent, white, 0.55) } else { mix(p.accent, p.text, 0.25) };
        SkyColors {
            sky_top,
            sky_horizon,
            ground,
            star,
            axis,
            flash: if p.dark { white } else { mix(p.accent, white, 0.85) },
            label: p.text_secondary,
            label_major: p.text,
            accent: p.accent,
            selected: if p.dark { mix(p.accent, white, 0.3) } else { p.accent },
            window: if p.dark {
                Rgba { r: 1.0, g: 0.8, b: 0.45, a: 1.0 }
            } else {
                Rgba { r: 0.95, g: 0.64, b: 0.2, a: 1.0 }
            },
            ground_rest: if p.dark { mix(ground, night, 0.45) } else { mix(ground, p.text, 0.05) },
            dawn: if p.dark {
                Rgba { r: 0.98, g: 0.6, b: 0.4, a: 0.24 }
            } else {
                Rgba { r: 1.0, g: 0.78, b: 0.5, a: 0.2 }
            },
            night: if p.dark { Rgba { a: 0.35, ..night } } else { Rgba { a: 0.06, ..mix(p.accent, night, 0.5) } },
            backdrop: Rgba { a: if p.dark { 0.055 } else { 0.05 }, ..p.text },
            segments: std::array::from_fn(|rank| segment(rank, p.dark)),
            halo: p.dark,
            stars: if p.dark { 1.0 } else { 0.3 },
            streak: if p.dark { white } else { axis },
            flash_strong: if p.dark { 0.5 } else { 0.4 },
        }
    }

    /// The color of a segment of class rank `rank` ([`FOLDER_RANK`], else a `FileClass` plus one).
    pub(crate) fn segment(&self, rank: u8) -> Rgba {
        self.segments[usize::from(rank).min(SEGMENT_RANKS - 1)]
    }

    /// Text on a segment of color `under`: dark ink on the light tints, white on the deep ones.
    pub(crate) fn on_segment(&self, under: Rgba) -> Rgba {
        let luminance = 0.2126 * under.r + 0.7152 * under.g + 0.0722 * under.b;
        if luminance > 0.5 {
            Rgba { r: 0.07, g: 0.08, b: 0.11, a: 1.0 }
        } else {
            Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }
        }
    }

    /// The plaque on the ground: its fill and its outline.
    pub(crate) fn plaque(&self) -> (Rgba, Rgba) {
        (mix(self.ground, self.label_major, 0.10), mix(self.ground, self.axis, 0.45))
    }
}

/// The color of a segment of class rank `rank` on a dark ground (`dark`) or a light one.
fn segment(rank: usize, dark: bool) -> Rgba {
    // (hue, saturation): soft tints, like the colors of stars.
    if rank == usize::from(FOLDER_RANK) {
        // Explorer's folder yellow, which no file class comes near.
        let light = if dark { 0.62 } else { 0.5 };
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
    let light = if dark { 0.78 } else { 0.42 };
    let sat = if dark { sat } else { (sat + 0.1).min(1.0) };
    Rgba::from(hsla(hue, sat, light, 1.0))
}
