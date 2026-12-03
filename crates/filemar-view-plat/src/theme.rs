//! Sizes, durations and overlay colors of the platformer view (this crate). The world's own pixel colors are its
//! art (the `art` module); what is here is how the camera moves and how the crisp text on top looks.

use gpui::Rgba;
use std::time::Duration;

/// The camera: how far it looks ahead in the walking direction (tiles), and how fast it follows sideways and up or
/// down (per second; higher is quicker).
pub(crate) const LOOK_AHEAD: f32 = 2.5;
pub(crate) const FOLLOW_X: f32 = 6.0;
pub(crate) const FOLLOW_Y: f32 = 4.0;
/// How much room (tiles) the camera keeps above the character's feet where the view is too low for the whole
/// vertical budget.
pub(crate) const HEAD_ROOM: f32 = 6.0;
/// Parallax: how fast the far and the near background layer move with the camera.
pub(crate) const PARALLAX_FAR: f32 = 0.2;
pub(crate) const PARALLAX_NEAR: f32 = 0.5;
/// The longest step one frame simulates (seconds).
pub(crate) const STEP_MAX: f32 = 0.05;
/// Folders at least this deep below their drive look underground.
pub(crate) const UNDERGROUND: usize = 4;
/// Files changed within this time sparkle; files untouched for longer than the second look weathered.
pub(crate) const RECENT: Duration = Duration::from_secs(24 * 3600);
pub(crate) const OLD: Duration = Duration::from_secs(2 * 365 * 24 * 3600);
/// How many times the cleanup mode's 16-pixel critters are drawn (the files' own sprites are 32 pixels, the same
/// for every file: the pedestal shows the size), and how far behind a stack's front file its other files show
/// (pixels).
pub(crate) const CRITTER_SCALE: f32 = 1.5;
pub(crate) const STACK_OFFSET: f32 = 3.0;
/// Paintings: the thumbnail size asked of the icon cache (pixels), and how many arriving ones are shrunk per frame.
pub(crate) const THUMB_PX: u32 = 64;
pub(crate) const THUMBS_PER_FRAME: usize = 6;
/// A fanned-out stack gathers again once the character is this many slots away from its files.
pub(crate) const GATHER_SLOTS: f32 = 1.0;
/// Click-to-move: how close to its goal the character stops (tiles), how far ahead of its edge it looks for higher
/// terrain to jump onto (tiles), and how long it tries at most (seconds).
pub(crate) const AUTO_NEAR: f32 = 0.15;
pub(crate) const AUTO_JUMP: f32 = 0.35;
pub(crate) const AUTO_MAX: f32 = 8.0;
/// Type-ahead: letters typed within this many seconds of the last one continue the name.
pub(crate) const TYPE_AHEAD: f64 = 1.0;

/// Durations (seconds): the circle closing before a door's level and opening after it, a new file dropping in, a
/// removed one fading, the interact pose, a message staying.
pub(crate) const IRIS: f32 = 0.14;
/// How far the circle stays open while the next folder is still being read.
pub(crate) const IRIS_WAITING: f32 = 0.12;
pub(crate) const DROP_IN: f32 = 0.35;
pub(crate) const FADE: f32 = 0.4;
pub(crate) const POSE: f32 = 0.18;
pub(crate) const TOAST: f64 = 3.0;
/// A rung bell: how long it swings (seconds), how fast (radians per second) and how far its mouth leans at first
/// (pixels).
pub(crate) const RING: f32 = 0.6;
pub(crate) const RING_SPEED: f32 = 24.0;
pub(crate) const RING_LEAN: f32 = 3.0;

/// The bar along the top: height, padding, gap between fields, the free-space gauge; the progress strip along the
/// bottom: height and the least room between two of its labels.
pub(crate) const HUD_HEIGHT: f32 = 30.0;
pub(crate) const HUD_PAD: f32 = 10.0;
pub(crate) const HUD_GAP: f32 = 18.0;
pub(crate) const GAUGE_W: f32 = 64.0;
pub(crate) const GAUGE_H: f32 = 8.0;
pub(crate) const STRIP_HEIGHT: f32 = 24.0;
pub(crate) const STRIP_GAP: f32 = 6.0;
/// The size legend: a bar's width and its height per class (window pixels), the gap between entries.
pub(crate) const LEGEND_BAR: f32 = 4.0;
pub(crate) const LEGEND_GAP: f32 = 10.0;
/// Label plates: padding, corner radius, widest name; the info bubble's width.
pub(crate) const PLATE_PAD: f32 = 5.0;
pub(crate) const PLATE_RADIUS: f32 = 4.0;
pub(crate) const LABEL_MAX: f32 = 220.0;
pub(crate) const BUBBLE_W: f32 = 420.0;
/// The overlay lists (warp to, fast travel, backpack): width, row height, rows shown, the most matches kept.
pub(crate) const LIST_W: f32 = 520.0;
pub(crate) const LIST_ROW: f32 = 26.0;
pub(crate) const LIST_ROWS: usize = 12;
pub(crate) const FIND_MAX: usize = 500;
/// The world map: margin, node radius, row height per level of depth, the most folders remembered and children
/// shown; the overview: cell size and gap.
pub(crate) const MAP_MARGIN: f32 = 28.0;
pub(crate) const MAP_NODE: f32 = 7.0;
pub(crate) const MAP_ROW: f32 = 64.0;
pub(crate) const VISITED_MAX: usize = 400;
pub(crate) const MAP_CHILDREN: usize = 40;
pub(crate) const OVERVIEW_CELL: f32 = 14.0;
pub(crate) const OVERVIEW_GAP: f32 = 3.0;
/// The subfolders whose entry counts are read for their doors at most.
pub(crate) const SCAN_FOLDERS: usize = 2000;

/// Overlay colors: plates, their text, the high-contrast plate, the bars' background, outlines, the way-up and the
/// way-on sign, signposts, the gauge, the shade under panels.
pub(crate) const PLATE: Rgba = rgba(0x101218, 0.78);
pub(crate) const PLATE_TEXT: Rgba = rgba(0xF4F4F4, 1.0);
pub(crate) const PLATE_DIM: Rgba = rgba(0xB8BCC4, 1.0);
pub(crate) const PLATE_SOLID: Rgba = rgba(0x000000, 1.0);
pub(crate) const BAR_BG: Rgba = rgba(0x16181D, 0.92);
pub(crate) const OUTLINE: Rgba = rgba(0x000000, 0.7);
pub(crate) const WAY_UP: Rgba = rgba(0x3CC864, 1.0);
pub(crate) const WAY_ON: Rgba = rgba(0x5AA0E6, 1.0);
pub(crate) const SIGN_TEXT: Rgba = rgba(0x2A1A0A, 1.0);
pub(crate) const GAUGE_LOW: Rgba = rgba(0xE0503A, 1.0);
pub(crate) const GAUGE_OK: Rgba = rgba(0x6CCB5F, 1.0);
pub(crate) const WHITE: Rgba = rgba(0xFFFFFF, 1.0);
pub(crate) const SHADE: Rgba = rgba(0x000000, 0.6);

const fn rgba(rgb: u32, a: f32) -> Rgba {
    Rgba {
        r: ((rgb >> 16) & 0xFF) as f32 / 255.0,
        g: ((rgb >> 8) & 0xFF) as f32 / 255.0,
        b: (rgb & 0xFF) as f32 / 255.0,
        a,
    }
}
