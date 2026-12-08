//! Sizes and colors of the metro map view (this crate), drawn like a flat transit map: a plain paper ground with a
//! faint dot grid (a deep navy night in dark themes), thick lines in flat colors running straight from station to
//! station, white stations ringed in their line's color, the top station ringed in ink, bold names, and the tab's
//! folder filled orange with a soft halo under an orange "YOU" tag. The departures board beside the map lists the
//! tab's items under a dark title band with warm yellow letters, like a station's board.

use crate::model::{LineId, Metrics, StationKind};
use filemar_ui_base::axis::Orientation;
use filemar_ui_base::theme::{Palette, mix};
use gpui::Rgba;
use std::time::Duration;

/// Line width at zoom 1.
pub(crate) const LINE: f32 = 10.0;
/// Station radii and ring widths: the top, a stop.
pub(crate) const TOP_RADIUS: f32 = 13.0;
pub(crate) const TOP_RING: f32 = 5.0;
pub(crate) const STOP_RADIUS: f32 = 9.0;
pub(crate) const STOP_RING: f32 = 4.0;
/// Distance between the top and the first level and between deeper levels, and the least room between two
/// neighbors' station and name; top to bottom, and left to right (names below their station).
pub(crate) const TOP_GAP: f32 = 150.0;
pub(crate) const LEVEL_GAP: f32 = 100.0;
pub(crate) const SIBLING_GAP: f32 = 30.0;
pub(crate) const TOP_GAP_HORIZONTAL: f32 = 240.0;
pub(crate) const LEVEL_GAP_HORIZONTAL: f32 = 200.0;
pub(crate) const SIBLING_GAP_HORIZONTAL: f32 = 16.0;
/// Room above the top station (top to bottom) for its halo, the "YOU" tag and its name.
pub(crate) const TOP_ROOM: f32 = 100.0;
/// Room between a station and its name; names longer than this are shortened in the middle.
pub(crate) const LABEL_GAP: f32 = 10.0;
pub(crate) const LABEL_MAX: f32 = 170.0;
pub(crate) const LABEL_MAX_HORIZONTAL: f32 = 170.0;
/// Room between a name and its "+n" count of subfolders not shown.
pub(crate) const COUNT_GAP: f32 = 8.0;
/// Subfolders the top and the "YOU" station show at most.
pub(crate) const FOLD: usize = 8;
/// The "YOU" tag: padding around its text, distance above the halo, corner radius, the pointer's half width and
/// height; the halo's radius as a multiple of the station's, and the white ring inside the orange fill.
pub(crate) const YOU_PAD: f32 = 5.0;
pub(crate) const YOU_GAP: f32 = 2.0;
pub(crate) const YOU_RADIUS: f32 = 6.0;
pub(crate) const YOU_POINTER: f32 = 6.0;
pub(crate) const YOU_POINTER_HEIGHT: f32 = 6.0;
pub(crate) const YOU_HALO: f32 = 2.4;
pub(crate) const YOU_RING: f32 = 3.0;
/// The faint dot grid of the ground: spacing, dot size, and the least zoom it shows at.
pub(crate) const GRID: f32 = 32.0;
pub(crate) const GRID_DOT: f32 = 2.4;
pub(crate) const GRID_ZOOM_MIN: f32 = 0.6;
/// Room around the map when it is fitted to the view.
pub(crate) const MARGIN: f32 = 48.0;
/// Zoom limits, the least zoom a map is fitted to (a bigger map scrolls instead of shrinking), one wheel notch's
/// factor, and the least zoom at which names are drawn.
pub(crate) const ZOOM_MIN: f32 = 0.4;
pub(crate) const ZOOM_MAX: f32 = 2.0;
pub(crate) const ZOOM_FIT_MIN: f32 = 0.75;
pub(crate) const ZOOM_STEP: f32 = 1.15;
pub(crate) const LABEL_ZOOM_MIN: f32 = 0.5;
/// Pointer movement (pixels) after which a press pans instead of clicking, and the pixels around a station that
/// still hit it.
pub(crate) const DRAG_THRESHOLD: f32 = 4.0;
pub(crate) const HIT_SLACK: f32 = 4.0;
/// Pixels one wheel notch scrolls.
pub(crate) const WHEEL_STEP: f32 = 60.0;
/// Seconds "YOU" travels along the lines to a new station while the stations glide to their new places (also
/// when a station unfolds).
pub(crate) const TRAVEL: Duration = Duration::from_millis(250);
/// The keyboard focus ring: its distance outside a station's circle and its width.
pub(crate) const FOCUS_GAP: f32 = 4.0;
pub(crate) const FOCUS_WIDTH: f32 = 2.0;
/// The soft halo of the station under the pointer: its radius as a multiple of the station's, and its opacity.
pub(crate) const HOVER_HALO: f32 = 1.9;
pub(crate) const HOVER_ALPHA: f32 = 0.25;
/// Pixels around a "+n" count that still hit it.
pub(crate) const COUNT_SLACK: f32 = 4.0;
/// The folder scan: levels below the top station, folders at most, subfolders read per folder.
pub(crate) const SCAN_LEVELS: u8 = 6;
pub(crate) const SCAN_FOLDERS: u32 = 1500;
pub(crate) const SCAN_PER_FOLDER: u32 = 100;

/// The states of a station: dashes of a dashed ring or segment (cut, link, another file system), the width of the
/// bar crossing out a folder without access and how far it reaches as a multiple of the station's radius, the
/// opacity of what the search leaves out and the width of a match's ring.
pub(crate) const DASH: f32 = 7.0;
pub(crate) const DASH_GAP: f32 = 5.0;
pub(crate) const CROSS: f32 = 2.5;
pub(crate) const CROSS_REACH: f32 = 1.4;
pub(crate) const SEARCH_FADE: f32 = 0.22;
pub(crate) const MATCH_RING: f32 = 3.0;
/// The departures board: its default and least width, the least view width that still shows it beside the map, the
/// height of its title band, the width of its size column and the pixels beside its divider that grab it.
pub(crate) const BOARD_WIDTH: f32 = 320.0;
pub(crate) const BOARD_MIN: f32 = 200.0;
pub(crate) const BOARD_VIEW_MIN: f32 = 560.0;
pub(crate) const BOARD_TITLE: f32 = 54.0;
pub(crate) const BOARD_SIZE_COLUMN: f32 = 84.0;
pub(crate) const BOARD_GRIP: f32 = 4.0;
/// The share of the view the board takes at the most.
pub(crate) const BOARD_SHARE_MAX: f32 = 0.6;

/// The radius of a station's circle at zoom 1.
pub(crate) fn radius(kind: StationKind) -> f32 {
    match kind {
        StationKind::Top => TOP_RADIUS,
        StationKind::Stop => STOP_RADIUS,
    }
}

/// The width of a station's ring at zoom 1.
pub(crate) fn ring(kind: StationKind) -> f32 {
    match kind {
        StationKind::Top => TOP_RING,
        StationKind::Stop => STOP_RING,
    }
}

/// The longest station name of a map lying `orientation`; left to right, names stand below their station.
pub(crate) fn label_max(orientation: Orientation) -> f32 {
    match orientation {
        Orientation::Horizontal => LABEL_MAX_HORIZONTAL,
        Orientation::Vertical => LABEL_MAX,
    }
}

/// The layout's sizes for a map lying `orientation`; left to right, names stand below their station.
pub(crate) fn metrics(orientation: Orientation, label_height: f32) -> Metrics {
    let (top_gap, level_gap, sibling_gap) = match orientation {
        Orientation::Horizontal => (TOP_GAP_HORIZONTAL, LEVEL_GAP_HORIZONTAL, SIBLING_GAP_HORIZONTAL),
        Orientation::Vertical => (TOP_GAP, LEVEL_GAP, SIBLING_GAP),
    };
    Metrics {
        top_gap,
        level_gap,
        sibling_gap,
        top_radius: TOP_RADIUS,
        stop_radius: STOP_RADIUS,
        label_gap: LABEL_GAP,
        label_height,
        fold: FOLD,
    }
}

/// A color of the line palette: a flat hue, or the ink, which turns light on a dark ground.
#[derive(Clone, Copy)]
enum LineColor {
    Flat(u32),
    Ink,
}

/// The line palette: orange, teal and ink first, then further flat hues.
const LINES: [LineColor; 8] = [
    LineColor::Flat(0xFF7A2F),
    LineColor::Flat(0x1F9E9A),
    LineColor::Ink,
    LineColor::Flat(0xE2413B),
    LineColor::Flat(0x3D7BD9),
    LineColor::Flat(0x8E4FC8),
    LineColor::Flat(0xE0A800),
    LineColor::Flat(0x2E9E5B),
];
const INK: u32 = 0x1F2A48;
const INK_LIGHT: u32 = 0xD5DCEB;
const YOU: u32 = 0xFF7A2F;
/// The departures board's title band and letters, the rim of a folder without access, the dashes of another file
/// system.
const BOARD: u32 = 0x1F2A48;
const BOARD_NIGHT: u32 = 0x0B1020;
const BOARD_TEXT: u32 = 0xFFC93C;
const DENIED: u32 = 0xD93A2B;
const FOREIGN: u32 = 0x9AA0AC;

pub(crate) struct MetroColors {
    pub(crate) ground: Rgba,
    pub(crate) grid: Rgba,
    /// A station's fill, and the ring of the top station.
    pub(crate) station: Rgba,
    pub(crate) ink: Rgba,
    /// Names, and the "+n" counts.
    pub(crate) label: Rgba,
    pub(crate) count: Rgba,
    pub(crate) you: Rgba,
    pub(crate) you_text: Rgba,
    /// The fill of a selected station, and the ring of a search match.
    pub(crate) selected: Rgba,
    pub(crate) matched: Rgba,
    /// A folder without access (gray fill, red rim), the segment to another file system.
    pub(crate) denied_fill: Rgba,
    pub(crate) denied: Rgba,
    pub(crate) foreign: Rgba,
    /// The departures board's title band, its letters and the divider beside the board.
    pub(crate) board: Rgba,
    pub(crate) board_text: Rgba,
    pub(crate) divider: Rgba,
}

impl MetroColors {
    pub(crate) fn new(p: &Palette) -> MetroColors {
        let rgb = filemar_ui_base::color::hex;
        let paper = rgb(0xF5F0E6);
        let (ground, station, ink) = p
            .brightness
            .dark_or((mix(p.content, rgb(0x161C2C), 0.8), paper, rgb(INK_LIGHT)), (paper, rgb(0xFFFFFF), rgb(INK)));
        MetroColors {
            ground,
            grid: mix(ground, ink, 0.13),
            station,
            ink,
            label: ink,
            count: mix(ground, ink, 0.5),
            you: rgb(YOU),
            you_text: rgb(0xFFFFFF),
            selected: p.accent,
            matched: p.accent,
            denied_fill: mix(ground, rgb(FOREIGN), 0.6),
            denied: rgb(DENIED),
            foreign: rgb(FOREIGN),
            board: rgb(p.brightness.dark_or(BOARD_NIGHT, BOARD)),
            board_text: rgb(BOARD_TEXT),
            divider: p.divider,
        }
    }

    /// The color of line `line` (repeating after the palette's end; the ink without a line).
    pub(crate) fn line(&self, line: Option<LineId>) -> Rgba {
        match line.map(|line| LINES[line.index() % LINES.len()]) {
            Some(LineColor::Flat(hue)) => filemar_ui_base::color::hex(hue),
            Some(LineColor::Ink) | None => self.ink,
        }
    }

    /// The color of a line in the folder color `color` (the user's choice) or else in its own.
    pub(crate) fn line_in(&self, line: Option<LineId>, color: Option<filemar_core::folder_colors::Rgb>) -> Rgba {
        match color {
            Some(c) => filemar_ui_base::color::RgbExt::to_rgba(c),
            None => self.line(line),
        }
    }
}
