//! Sizes, durations and overlay colors of the platformer view (this crate). The world's own pixel colors are its
//! art (the `art` module); what is here is how the camera moves and how the crisp text on top looks.

use filemar_ui_base::color::hex_alpha;
use filemar_ui_base::geom::V2;
use gpui::Rgba;

/// The camera: how far it looks ahead in the walking direction (tiles), and how fast it follows sideways and up or
/// down (per second; higher is quicker).
pub(crate) const LOOK_AHEAD: f32 = 2.5;
pub(crate) const FOLLOW_X: f32 = 6.0;
pub(crate) const FOLLOW_Y: f32 = 4.0;
/// How long the level takes to glide to another zoom (seconds).
pub(crate) const ZOOM_GLIDE: f32 = 0.15;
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
/// How many times the cleanup mode's 16-pixel critters are drawn (as large as the files' own sprites), and how far
/// behind a stack's front file its other files show
/// (pixels).
pub(crate) const CRITTER_SCALE: f32 = 1.5;
pub(crate) const STACK_OFFSET: f32 = 2.0;
/// Paintings: the thumbnail size asked of the icon cache (pixels), and how many arriving ones are shrunk per frame.
pub(crate) const THUMB_PX: u32 = 64;
pub(crate) const THUMBS_PER_FRAME: usize = 6;
/// A fanned-out stack gathers again once the character is this many slots away from its files.
pub(crate) const GATHER_SLOTS: f32 = 1.0;
/// Click-to-move: how close to its goal the character stops (tiles), and how long it tries at most (seconds).
pub(crate) const AUTO_NEAR: f32 = 0.15;
pub(crate) const AUTO_MAX: f32 = 8.0;
/// Type-ahead: letters typed within this many seconds of the last one continue the name.
pub(crate) const TYPE_AHEAD: f64 = 1.0;

/// Durations (seconds): the circle closing before a door's level and opening after it, a new file dropping in, a
/// removed one fading, the interact pose.
pub(crate) const IRIS: f32 = 0.14;
/// How far the circle stays open while the next folder is still being read.
pub(crate) const IRIS_WAITING: f32 = 0.12;
pub(crate) const DROP_IN: f32 = 0.35;
pub(crate) const FADE: f32 = 0.4;
pub(crate) const POSE: f32 = 0.18;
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
/// The size legend: a meter bar's width and its height per step (window pixels), the gap between two bars, how
/// much of the dim text's color an unlit bar keeps, the gap between entries.
pub(crate) const LEGEND_BAR: f32 = 4.0;
pub(crate) const LEGEND_BAR_GAP: f32 = 2.0;
pub(crate) const LEGEND_UNLIT: f32 = 0.35;
pub(crate) const LEGEND_GAP: f32 = 10.0;
/// Label plates: padding, corner radius, widest name; the info bubble's width.
pub(crate) const PLATE_PAD: f32 = filemar_view::explore::plate::PAD;
pub(crate) const PLATE_RADIUS: f32 = filemar_view::explore::plate::RADIUS;
pub(crate) const LABEL_MAX: f32 = 220.0;
pub(crate) const BUBBLE_W: f32 = 420.0;
/// The overlay lists (warp to, fast travel, backpack): width, row height, rows shown, the most matches kept.
pub(crate) const LIST_W: f32 = filemar_view::explore::panel::WIDTH;
pub(crate) const LIST_ROW: f32 = filemar_view::explore::panel::ROW;
pub(crate) const LIST_ROWS: usize = filemar_view::explore::panel::ROWS;
/// The world map: margin, node radius, row height per level of depth, the most folders remembered and children
/// shown; the overview: cell size and gap.
pub(crate) const MAP_MARGIN: f32 = 28.0;
pub(crate) const MAP_NODE: f32 = 7.0;
/// The arrow over the folder chosen with the arrow keys: how far above the node's middle its tip is, its height and
/// half its width.
pub(crate) const MAP_CHOSEN_ABOVE: f32 = 13.0;
pub(crate) const MAP_CHOSEN_H: f32 = 9.0;
pub(crate) const MAP_CHOSEN_HALF: f32 = 7.0;
pub(crate) const MAP_ROW: f32 = 64.0;
pub(crate) const MAP_CHILDREN: usize = 40;
pub(crate) const OVERVIEW_CELL: f32 = 14.0;
pub(crate) const OVERVIEW_GAP: f32 = 3.0;
/// The subfolders whose entry counts are read for their doors at most.
pub(crate) const SCAN_FOLDERS: usize = 2000;

/// Overlay colors: plates, their text, the high-contrast plate, the bars' background, outlines, the way-up and the
/// way-on sign, the gauge, the shade under panels.
pub(crate) const PLATE: Rgba = hex_alpha(0x101218, 0.78);
pub(crate) const PLATE_TEXT: Rgba = hex_alpha(0xF4F4F4, 1.0);
pub(crate) const PLATE_DIM: Rgba = hex_alpha(0xB8BCC4, 1.0);
/// The colors of text on plates, unless the labels are set to high contrast.
pub(crate) const PLATE_LOOK: filemar_view::explore::plate::Plate =
    filemar_view::explore::plate::Plate { fill: PLATE, text: PLATE_TEXT, dim: PLATE_DIM };
pub(crate) const PLATE_SOLID: Rgba = hex_alpha(0x000000, 1.0);
pub(crate) const BAR_BG: Rgba = hex_alpha(0x16181D, 0.92);
pub(crate) const OUTLINE: Rgba = hex_alpha(0x000000, 0.7);
pub(crate) const WAY_UP: Rgba = hex_alpha(0x3CC864, 1.0);
pub(crate) const WAY_ON: Rgba = hex_alpha(0x5AA0E6, 1.0);
pub(crate) const GAUGE_LOW: Rgba = hex_alpha(0xE0503A, 1.0);
pub(crate) const GAUGE_OK: Rgba = hex_alpha(0x6CCB5F, 1.0);
pub(crate) const WHITE: Rgba = hex_alpha(0xFFFFFF, 1.0);
pub(crate) const SHADE: Rgba = hex_alpha(0x000000, 0.6);

/// How far below the pointer the feet of the character held by the mouse hang (tiles), and how far around its
/// feet a press picks it up (tiles: to each side, and upwards).
pub(crate) const LIFT_HANG: f32 = 0.6;
pub(crate) const LIFT_REACH_X: f32 = 0.7;
pub(crate) const LIFT_REACH_UP: f32 = 1.4;

/// How far beyond the character (or the end of its run) the next file for Ctrl+← and Ctrl+→ must stand (tiles), so
/// the file it stands at is not the next one.
pub(crate) const DASH_GAP: f32 = 0.5;

/// A zone's banner: how much of the plate's fill shows behind its name, the space around the name inside the
/// banner and between the banner and its zone's ends or the view's edges (window pixels), its corners' radius, and
/// how fast it moves against the camera (the near background layer's pace).
pub(crate) const BANNER_FILL: f32 = 0.45;
pub(crate) const BANNER_PAD: V2 = V2 { x: 18.0, y: 4.0 };
pub(crate) const BANNER_MARGIN: f32 = 12.0;
pub(crate) const BANNER_RADIUS: f32 = 6.0;
pub(crate) const BANNER_PARALLAX: f32 = PARALLAX_NEAR;

/// How strongly the beam over a match of the filter's search tints what lies behind it, at its foot and middle.
pub(crate) const BEAM_ALPHA: f32 = 0.55;
