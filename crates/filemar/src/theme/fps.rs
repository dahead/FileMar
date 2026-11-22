//! Sizes, speeds, durations and colors of the first-person view (`list/fps`). The world's own textures and sprites
//! are its art (`list/fps/art.rs`); what is here is how fast it moves and how the crisp overlays on top look.

use gpui::Rgba;

/// Walking speed (cells per second), the factor Shift runs with, and turning with keys (radians per second).
pub const WALK_SPEED: f32 = 4.5;
pub const RUN_FACTOR: f32 = 1.8;
pub const TURN_SPEED: f32 = 2.6;
/// Mouse look: radians per pixel of motion at speed 5 (of 1 to 10).
pub const MOUSE_TURN: f32 = 0.0022;
/// The longest step one frame simulates (seconds), so a stall does not throw the player through a room.
pub const STEP_MAX: f32 = 0.05;
/// How far the crosshair picks items and doors (cells), and with the beam gun.
pub const AIM_RANGE: f32 = 8.0;
pub const BEAM_RANGE: f32 = 48.0;
/// The crosshair also picks a sprite this close to it (pixels of the world image).
pub const AIM_SLACK: f32 = 3.0;
/// Doors show their label up to this distance, files their name up to the second one, zones' signs up to the third
/// (cells). Doors up to `DOOR_FAR_RANGE` show their name when they are within `FAR_LABEL_CONE` (a share of the
/// view's width) of the crosshair.
pub const DOOR_LABEL_RANGE: f32 = 9.0;
pub const FILE_LABEL_RANGE: f32 = 3.5;
pub const SIGN_LABEL_RANGE: f32 = 16.0;
pub const DOOR_FAR_RANGE: f32 = 32.0;
pub const FAR_LABEL_CONE: f32 = 0.18;
/// Doors never get darker than this, so the way on shows from afar.
pub const DOOR_LIGHT: f32 = 0.75;
/// The most letters of a wing's guide words.
pub const GUIDE_MAX: usize = 14;
/// The area tagger takes every file this close to what the crosshair is on (cells).
pub const AREA_RADIUS: f32 = 2.5;
/// Light: full brightness near the player, falling off to `SHADE_MIN` at `LIGHT_RANGE` cells, in `SHADE_LEVELS`
/// steps like a limited palette.
pub const LIGHT_RANGE: f32 = 16.0;
/// The light's reach in a room times the factor of its newest item's age (seconds): changed within the first age,
/// within the second, or older.
pub const LIGHT_AGE: [(i64, f32); 3] = [(7 * 24 * 3600, 1.3), (365 * 24 * 3600, 1.0), (0, 0.7)];
pub const SHADE_MIN: f32 = 0.3;
pub const SHADE_LEVELS: f32 = 16.0;
/// Walls facing north or south are a little darker, so corners read.
pub const SIDE_SHADE: f32 = 0.8;
/// Files changed within this many seconds glow; files untouched for longer than the second look worn.
pub const RECENT_SECS: i64 = 24 * 3600;
pub const OLD_SECS: i64 = 2 * 365 * 24 * 3600;
/// File sprites: height at the smallest and at the largest size (fraction of a wall), and the size (bytes, log 10)
/// that reaches the largest.
pub const SPRITE_MIN: f32 = 0.3;
pub const SPRITE_MAX: f32 = 0.85;
pub const SPRITE_FULL_LOG: f32 = 9.5;
/// Folder doors: the opening's height for an empty folder and for a folder of `DOOR_FULL` or more entries.
pub const DOOR_MIN: f32 = 0.55;
pub const DOOR_MAX: f32 = 0.92;
pub const DOOR_FULL: f32 = 1000.0;
/// Head bob: height (fraction of the image) and steps per cell walked.
pub const BOB_HEIGHT: f32 = 0.012;
pub const BOB_RATE: f32 = 2.2;

/// Durations (seconds): walking into a door, walking out to the parent folder, a new file appearing, a removed
/// file fading, the weapon's flash, the beam on its way, a message staying.
pub const ENTER: f32 = 0.22;
pub const LEAVE: f32 = 0.32;
pub const SPAWN: f32 = 0.3;
pub const FADE: f32 = 0.4;
pub const FLASH: f32 = 0.12;
pub const BEAM: f32 = 0.28;
pub const TOAST: f64 = 3.0;

/// The status bar along the bottom: height, padding, gap between its fields, the free-space gauge's width.
pub const HUD_HEIGHT: f32 = 30.0;
pub const HUD_PAD: f32 = 10.0;
pub const HUD_GAP: f32 = 18.0;
pub const GAUGE_W: f32 = 64.0;
pub const GAUGE_H: f32 = 8.0;
/// The inventory bar above it: slot size and gap.
pub const SLOT: f32 = 26.0;
pub const SLOT_GAP: f32 = 4.0;
/// Crosshair arms (small, medium, large), their gap from the center and their width.
pub const CROSSHAIR: [f32; 3] = [5.0, 8.0, 12.0];
pub const CROSSHAIR_GAP: f32 = 3.0;
pub const CROSSHAIR_W: f32 = 2.0;
/// Label plates: padding, corner radius, widest name; the aimed item's panel: width and distance from the top.
pub const PLATE_PAD: f32 = 5.0;
pub const PLATE_RADIUS: f32 = 4.0;
pub const LABEL_MAX: f32 = 180.0;
pub const PANEL_W: f32 = 440.0;
pub const PANEL_TOP: f32 = 14.0;
/// The overlay lists (find, teleport, inventory): width, row height, rows shown, the most matches kept.
pub const LIST_W: f32 = 520.0;
pub const LIST_ROW: f32 = 26.0;
pub const LIST_ROWS: usize = 12;
pub const FIND_MAX: usize = 500;
/// The automap: margin around it, the visited folders' column width and row height, the most folders remembered.
pub const MAP_MARGIN: f32 = 24.0;
pub const MAP_TREE_W: f32 = 300.0;
pub const MAP_ROW: f32 = 22.0;
pub const VISITED_MAX: usize = 400;
/// The automap shows the folders' and zones' names when a cell is at least this large (pixels).
pub const MAP_NAMES_CELL: f32 = 14.0;
/// The subfolders whose entry counts are read for their doors at most.
pub const SCAN_FOLDERS: usize = 2000;

/// Overlay colors: the plates under labels and panels, their text, the high-contrast plate, the HUD's background,
/// the crosshair's dark outline, the exit sign and the colors the crosshair can have.
pub const PLATE: Rgba = rgba(0x0E1014, 0.72);
pub const PLATE_TEXT: Rgba = rgba(0xF2F2F2, 1.0);
pub const PLATE_DIM: Rgba = rgba(0xB8BCC4, 1.0);
pub const PLATE_SOLID: Rgba = rgba(0x000000, 1.0);
pub const HUD_BG: Rgba = rgba(0x16181D, 0.92);
pub const OUTLINE: Rgba = rgba(0x000000, 0.7);
pub const EXIT_SIGN: Rgba = rgba(0x2FBF5A, 1.0);
pub const WING_SIGN: Rgba = rgba(0x5AA0E6, 1.0);
pub const ZONE_SIGN: Rgba = rgba(0xF2C230, 1.0);
pub const GAUGE_LOW: Rgba = rgba(0xE0503A, 1.0);
pub const GAUGE_OK: Rgba = rgba(0x6CCB5F, 1.0);
pub const GREEN: Rgba = rgba(0x7CFC6A, 1.0);
pub const YELLOW: Rgba = rgba(0xFFD84A, 1.0);
pub const WHITE: Rgba = rgba(0xFFFFFF, 1.0);
pub const SHADE_OVERLAY: Rgba = rgba(0x000000, 0.55);

const fn rgba(rgb: u32, a: f32) -> Rgba {
    Rgba {
        r: ((rgb >> 16) & 0xFF) as f32 / 255.0,
        g: ((rgb >> 8) & 0xFF) as f32 / 255.0,
        b: (rgb & 0xFF) as f32 / 255.0,
        a,
    }
}
