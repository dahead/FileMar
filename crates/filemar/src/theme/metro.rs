//! Sizes, durations and colors of the metro map view (`list/metro`), in the flat, calm look of a modern transit map
//! game: a plain paper ground (a dark slate one in dark themes), thick lines in saturated flat colors, white stations
//! with a thick dark outline (dark stations with a light outline in dark themes), no shadows or glows.

use super::{Palette, mix};
use filemar_core::metro::Metrics;
use gpui::Rgba;

/// Line width at zoom 1, and the distance between two lines running side by side.
pub const LINE: f32 = 6.0;
pub const BAND: f32 = 9.0;
/// Station radii (an interchange: two or more lines leave it) and the outline width.
pub const STOP_RADIUS: f32 = 7.0;
pub const INTERCHANGE_RADIUS: f32 = 10.0;
pub const OUTLINE: f32 = 3.0;
/// Least distance between two levels, and the least room between two neighbors' station and label.
pub const LEVEL_GAP: f32 = 72.0;
pub const SIBLING_GAP: f32 = 18.0;
/// Straight runs out of and into a station around a bend (top to bottom), and the radius of a bend.
pub const STUB: f32 = 16.0;
pub const ENTRY: f32 = 16.0;
pub const BEND: f32 = 12.0;
/// Room between a station and its label; labels longer than this are shortened in the middle.
pub const LABEL_GAP: f32 = 8.0;
pub const LABEL_MAX: f32 = 150.0;
/// Left to right: labels stand below their station and are at most this long (the stub keeps them clear of the
/// bends).
pub const LABEL_MAX_HORIZONTAL: f32 = 120.0;
/// Width of a "+n" label.
pub const MORE_LABEL: f32 = 28.0;
/// Subfolders a station shows at most; the rest are one "+n" station.
pub const FOLD: usize = 12;
/// The line's end beyond a terminus: its distance from the station and the crossbar's length.
pub const CAP_GAP: f32 = 6.0;
pub const CAP: f32 = 16.0;
/// The "YOU" tag: padding around its text, distance from the station, corner radius and its ring's width.
pub const YOU_PAD: f32 = 5.0;
pub const YOU_GAP: f32 = 6.0;
pub const YOU_RADIUS: f32 = 4.0;
pub const YOU_RING: f32 = 2.5;
/// The faint dot grid of the ground: spacing, dot size, and the least zoom it shows at.
pub const GRID: f32 = 32.0;
pub const GRID_DOT: f32 = 2.0;
pub const GRID_ZOOM_MIN: f32 = 0.6;
/// Room around the map when it is fitted to the view.
pub const MARGIN: f32 = 40.0;
/// Zoom limits (a big map scrolls instead of shrinking to dots), one wheel notch's factor, and the least zoom at
/// which labels are drawn.
pub const ZOOM_MIN: f32 = 0.45;
pub const ZOOM_MAX: f32 = 2.0;
pub const ZOOM_STEP: f32 = 1.15;
pub const LABEL_ZOOM_MIN: f32 = 0.6;
/// Pointer movement (pixels) after which a press pans instead of clicking, and the pixels around a station that
/// still hit it.
pub const DRAG_THRESHOLD: f32 = 4.0;
pub const HIT_SLACK: f32 = 4.0;
/// Pixels one wheel notch scrolls.
pub const WHEEL_STEP: f32 = 60.0;
/// Lines away from the way to "YOU" are mixed this much into the ground.
pub const MUTED: f32 = 0.45;
/// The folder scan: levels below the top station, folders at most, subfolders read per folder.
pub const SCAN_LEVELS: u8 = 6;
pub const SCAN_FOLDERS: u32 = 1500;
pub const SCAN_PER_FOLDER: u32 = 100;

/// The layout's sizes; left to right, the stub holds the label below a station.
pub fn metrics(horizontal: bool, label_height: f32) -> Metrics {
    let stub = if horizontal { INTERCHANGE_RADIUS + LABEL_GAP + LABEL_MAX_HORIZONTAL + LABEL_GAP } else { STUB };
    Metrics {
        level_gap: LEVEL_GAP,
        sibling_gap: SIBLING_GAP,
        band: BAND,
        stub,
        entry: ENTRY,
        bend: BEND,
        stop_radius: STOP_RADIUS,
        interchange_radius: INTERCHANGE_RADIUS,
        label_gap: LABEL_GAP,
        label_height,
        more_label: MORE_LABEL,
        fold: FOLD,
    }
}

/// The line palette: flat, saturated hues that stay apart on both grounds (orange is the "YOU" tag's).
const LINES: [u32; 10] =
    [0xE2413B, 0x2F6FD6, 0xF2B705, 0x2E9E5B, 0x8E4FC8, 0x18A3A8, 0xE0609E, 0x9A6B3F, 0x4FA9E8, 0x8BA33A];
const YOU: u32 = 0xF57C00;

pub struct MetroColors {
    pub ground: Rgba,
    pub grid: Rgba,
    pub station: Rgba,
    pub outline: Rgba,
    pub label: Rgba,
    /// The "+n" station and its spur.
    pub more: Rgba,
    pub you: Rgba,
    pub you_text: Rgba,
    lines: [Rgba; LINES.len()],
}

impl MetroColors {
    pub fn new(p: &Palette) -> MetroColors {
        let rgb = super::palettes::c;
        let white = rgb(0xFFFFFF);
        let (ground, station, outline) = if p.dark {
            let ground = mix(p.content, rgb(0x1B2128), 0.6);
            (ground, ground, rgb(0xE6E6E6))
        } else {
            (mix(p.content, rgb(0xF2EDE3), 0.85), white, rgb(0x2A2A2A))
        };
        MetroColors {
            ground,
            grid: mix(ground, p.text, 0.09),
            station,
            outline,
            label: p.text,
            more: mix(ground, p.text, 0.4),
            you: rgb(YOU),
            you_text: white,
            lines: LINES.map(rgb),
        }
    }

    /// The color of line `line` (repeating after the palette's end), mixed into the ground when `muted`.
    pub fn line(&self, line: u32, muted: bool) -> Rgba {
        let c = if line == filemar_core::metro::NO_LINE { self.more } else { self.lines[line as usize % LINES.len()] };
        if muted { mix(c, self.ground, MUTED) } else { c }
    }
}
