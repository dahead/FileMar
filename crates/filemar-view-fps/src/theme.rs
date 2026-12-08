//! Sizes, speeds, durations and colors of the first-person view (this crate). The world's own textures and sprites
//! are its art (the `art` module); what is here is how fast it moves and how the crisp overlays on top look.

use filemar_ui_base::color::hex_alpha;
use gpui::Rgba;
use std::time::Duration;

/// Walking speed (cells per second), the factor Shift runs with, and turning with keys (radians per second).
pub(crate) const WALK_SPEED: f32 = 4.5;
pub(crate) const RUN_FACTOR: f32 = 1.8;
pub(crate) const TURN_SPEED: f32 = 2.6;
/// Mouse look: radians per pixel of motion at the middle speed.
pub(crate) const MOUSE_TURN: f32 = 0.0022;
/// The longest step one frame simulates (seconds), so a stall does not throw the player through a room.
pub(crate) const STEP_MAX: f32 = 0.05;
/// How far the crosshair picks items and doors (cells), and with the beam gun.
pub(crate) const AIM_RANGE: f32 = 8.0;
pub(crate) const BEAM_RANGE: f32 = 48.0;
/// The crosshair also picks a sprite this close to it (pixels of the world image).
pub(crate) const AIM_SLACK: f32 = 3.0;
/// Doors show their label up to this distance, files their name up to the second one, zones' signs up to the third
/// (cells). Doors up to `DOOR_FAR_RANGE` show their name when they are within `FAR_LABEL_CONE` (a share of the
/// view's width) of the crosshair.
pub(crate) const DOOR_LABEL_RANGE: f32 = 9.0;
pub(crate) const FILE_LABEL_RANGE: f32 = 3.5;
pub(crate) const SIGN_LABEL_RANGE: f32 = 16.0;
pub(crate) const DOOR_FAR_RANGE: f32 = 32.0;
pub(crate) const FAR_LABEL_CONE: f32 = 0.18;
/// Doors never get darker than this, so the way on shows from afar.
pub(crate) const DOOR_LIGHT: f32 = 0.75;
/// The most letters of a wing's guide words.
pub(crate) const GUIDE_MAX: usize = 14;
/// The area tagger takes every file this close to what the crosshair is on (cells).
pub(crate) const AREA_RADIUS: f32 = 2.5;
/// Light: full brightness near the player, falling off to `SHADE_MIN` at `LIGHT_RANGE` cells, in `SHADE_LEVELS`
/// steps like a limited palette.
pub(crate) const LIGHT_RANGE: f32 = 16.0;
/// A room whose newest item changed within `within` is lit `factor` times as far.
pub(crate) struct LightBand {
    pub(crate) within: Duration,
    pub(crate) factor: f32,
}

/// The light's reach by the age of a room's newest item, the youngest band first; a room where everything is older
/// is lit `LIGHT_OLD` times as far.
pub(crate) const LIGHT_BANDS: [LightBand; 2] =
    [LightBand { within: days(7), factor: 1.3 }, LightBand { within: days(365), factor: 1.0 }];
pub(crate) const LIGHT_OLD: f32 = 0.7;
pub(crate) const SHADE_MIN: f32 = 0.3;
pub(crate) const SHADE_LEVELS: f32 = 16.0;
/// Walls facing north or south are a little darker, so corners read.
pub(crate) const SIDE_SHADE: f32 = 0.8;

const fn days(n: u64) -> Duration {
    Duration::from_secs(n * 24 * 3600)
}
/// File sprites: height at the smallest and at the largest size (fraction of a wall), and the size (bytes, log 10)
/// that reaches the largest.
pub(crate) const SPRITE_MIN: f32 = 0.3;
pub(crate) const SPRITE_MAX: f32 = 0.85;
pub(crate) const SPRITE_FULL_LOG: f32 = 9.5;
/// Folder doors: the opening's height for an empty folder and for a folder of `DOOR_FULL` or more entries.
pub(crate) const DOOR_MIN: f32 = 0.55;
pub(crate) const DOOR_MAX: f32 = 0.92;
pub(crate) const DOOR_FULL: f32 = 1000.0;
/// Head bob: height (fraction of the image) and steps per cell walked.
pub(crate) const BOB_HEIGHT: f32 = 0.012;
pub(crate) const BOB_RATE: f32 = 2.2;

/// Durations: walking into a door, walking out to the parent folder.
pub(crate) const ENTER: Duration = Duration::from_millis(220);
pub(crate) const LEAVE: Duration = Duration::from_millis(320);
/// Durations (seconds): a new file appearing, a removed file fading, the weapon's flash, the beam on its way.
pub(crate) const SPAWN: f32 = 0.3;
pub(crate) const FADE: f32 = 0.4;
pub(crate) const FLASH: f32 = 0.12;
pub(crate) const BEAM: f32 = 0.28;

/// The status bar along the bottom: height, padding, gap between its fields, the free-space gauge's width.
pub(crate) const HUD_HEIGHT: f32 = 30.0;
pub(crate) const HUD_PAD: f32 = 10.0;
pub(crate) const HUD_GAP: f32 = 18.0;
pub(crate) const GAUGE_W: f32 = 64.0;
pub(crate) const GAUGE_H: f32 = 8.0;
/// The inventory bar above it: slot size and gap.
pub(crate) const SLOT: f32 = 26.0;
pub(crate) const SLOT_GAP: f32 = 4.0;
impl crate::model::CrosshairSize {
    /// How long the crosshair's arms are.
    pub(crate) fn arm(self) -> f32 {
        match self {
            Self::Small => 5.0,
            Self::Medium => 8.0,
            Self::Large => 12.0,
        }
    }
}

/// The crosshair arms' gap from the center and their width.
pub(crate) const CROSSHAIR_GAP: f32 = 3.0;
pub(crate) const CROSSHAIR_W: f32 = 2.0;
/// Label plates: padding, corner radius, widest name; the aimed item's panel: width and distance from the top.
pub(crate) const PLATE_PAD: f32 = filemar_view::explore::plate::PAD;
pub(crate) const PLATE_RADIUS: f32 = filemar_view::explore::plate::RADIUS;
pub(crate) const LABEL_MAX: f32 = 180.0;
pub(crate) const PANEL_W: f32 = 440.0;
pub(crate) const PANEL_TOP: f32 = 14.0;
/// The overlay lists (find, teleport, inventory): width, row height, rows shown, the most matches kept.
pub(crate) const LIST_W: f32 = filemar_view::explore::panel::WIDTH;
pub(crate) const LIST_ROW: f32 = filemar_view::explore::panel::ROW;
pub(crate) const LIST_ROWS: usize = filemar_view::explore::panel::ROWS;
/// The automap: margin around it, the visited folders' column width and row height, the most folders remembered.
pub(crate) const MAP_MARGIN: f32 = 24.0;
pub(crate) const MAP_TREE_W: f32 = 300.0;
pub(crate) const MAP_ROW: f32 = 22.0;
/// The automap shows the folders' and zones' names when a cell is at least this large (pixels).
pub(crate) const MAP_NAMES_CELL: f32 = 14.0;
/// The subfolders whose entry counts are read for their doors at most.
pub(crate) const SCAN_FOLDERS: usize = 2000;

/// Overlay colors: the plates under labels and panels, their text, the high-contrast plate, the HUD's background,
/// the crosshair's dark outline, the exit sign and the colors the crosshair can have.
pub(crate) const PLATE: Rgba = hex_alpha(0x0E1014, 0.72);
pub(crate) const PLATE_TEXT: Rgba = hex_alpha(0xF2F2F2, 1.0);
pub(crate) const PLATE_DIM: Rgba = hex_alpha(0xB8BCC4, 1.0);
/// The colors of text on plates, unless the labels are set to high contrast.
pub(crate) const PLATE_LOOK: filemar_view::explore::plate::Plate =
    filemar_view::explore::plate::Plate { fill: PLATE, text: PLATE_TEXT, dim: PLATE_DIM };
pub(crate) const PLATE_SOLID: Rgba = hex_alpha(0x000000, 1.0);
pub(crate) const HUD_BG: Rgba = hex_alpha(0x16181D, 0.92);
pub(crate) const OUTLINE: Rgba = hex_alpha(0x000000, 0.7);
pub(crate) const EXIT_SIGN: Rgba = hex_alpha(0x2FBF5A, 1.0);
pub(crate) const WING_SIGN: Rgba = hex_alpha(0x5AA0E6, 1.0);
pub(crate) const ZONE_SIGN: Rgba = hex_alpha(0xF2C230, 1.0);
pub(crate) const GAUGE_LOW: Rgba = hex_alpha(0xE0503A, 1.0);
pub(crate) const GAUGE_OK: Rgba = hex_alpha(0x6CCB5F, 1.0);
pub(crate) const GREEN: Rgba = hex_alpha(0x7CFC6A, 1.0);
pub(crate) const YELLOW: Rgba = hex_alpha(0xFFD84A, 1.0);
pub(crate) const WHITE: Rgba = hex_alpha(0xFFFFFF, 1.0);
pub(crate) const SHADE_OVERLAY: Rgba = hex_alpha(0x000000, 0.55);
