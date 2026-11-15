//! Colors and sizes of the 3D landscape view (`list/scape`): the ground, sky and platforms come from the
//! palette, so every theme gets its own landscape; file classes keep their hues and take the palette's brightness.

use super::Palette;
use super::mix;
use filemar_core::scape::class::FileClass;
use filemar_core::scape::project::Side;
use gpui::Rgba;

/// Blocks farther away than this (world units) are not drawn; the fog reaches the horizon color there.
pub const DRAW_DISTANCE: f32 = 260.0;
/// Where the fog starts.
pub const FOG_START: f32 = 40.0;
/// Blocks drawn per frame at most (nearest first) with a graphics card, and without one.
pub const BLOCK_BUDGET: usize = 10_000;
pub const BLOCK_BUDGET_SOFTWARE: usize = 5000;
/// Blocks smaller than this on the screen (pixels) are drawn as two rectangles instead of three sides.
pub const DETAIL_PIXELS: f32 = 14.0;
/// Platform labels up to this distance; file labels up to the next one, the nearest ones only.
pub const PLATFORM_LABEL_DISTANCE: f32 = 90.0;
pub const FILE_LABEL_DISTANCE: f32 = 18.0;
pub const MAX_FILE_LABELS: usize = 60;
/// Ground grid: line spacing and how far around the camera it is drawn.
pub const GRID_SPACING: f32 = 4.0;
pub const GRID_RADIUS: f32 = 80.0;
/// Walking speed (units per second), the factor with Shift, and the turn per pixel of mouse movement (radians).
pub const WALK_SPEED: f32 = 12.0;
pub const SPRINT_FACTOR: f32 = 3.5;
pub const LOOK_PER_PIXEL: f32 = 0.004;
/// Distance one wheel notch (or one zoom step) moves the camera.
pub const WHEEL_STEP: f32 = 3.0;
/// Duration of a camera flight (seconds; zero with reduced motion).
pub const FLIGHT: f32 = 0.45;
/// Pointer movement (pixels) after which a press turns the view (or drags the items) instead of clicking.
pub const DRAG_THRESHOLD: f32 = 4.0;
/// Width of the rename field over a label.
pub const RENAME_WIDTH: f32 = 240.0;

/// The landscape's colors for one palette.
pub struct ScapeColors {
    pub sky_top: Rgba,
    pub horizon: Rgba,
    pub ground: Rgba,
    pub grid: Rgba,
    pub link: Rgba,
    pub platform: Rgba,
    /// A folder whose contents were not read.
    pub platform_unread: Rgba,
    pub label_bg: Rgba,
    pub label_text: Rgba,
    pub accent: Rgba,
    dark: bool,
}

impl ScapeColors {
    pub fn new(p: &Palette) -> ScapeColors {
        let black = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
        let white = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
        let (deep, far) = if p.dark { (black, white) } else { (white, black) };
        let ground = mix(p.content, deep, 0.25);
        ScapeColors {
            sky_top: mix(p.window, deep, 0.35),
            horizon: mix(p.content, p.accent, 0.18),
            ground,
            grid: mix(ground, p.accent, 0.28),
            link: mix(p.accent, far, 0.15),
            platform: mix(mix(p.layer, far, 0.22), p.accent, 0.12),
            platform_unread: mix(mix(p.layer, far, 0.15), Rgba { r: 0.85, g: 0.55, b: 0.2, a: 1.0 }, 0.35),
            label_bg: Rgba { a: 0.72, ..mix(p.content, deep, 0.4) },
            label_text: p.text,
            accent: p.accent,
            dark: p.dark,
        }
    }

    /// The color of a file block of `class`.
    pub fn file(&self, class: FileClass) -> Rgba {
        let (hue, sat) = match class {
            FileClass::Code => (0.6, 0.65),
            FileClass::Document => (0.13, 0.7),
            FileClass::Image => (0.36, 0.55),
            FileClass::Audio => (0.47, 0.6),
            FileClass::Video => (0.92, 0.55),
            FileClass::Archive => (0.02, 0.65),
            FileClass::Binary => (0.78, 0.45),
            FileClass::Other => (0.09, 0.18),
        };
        // Others are pale, so they stand apart from the bluish platforms.
        let light = if class == FileClass::Other {
            0.72
        } else if self.dark {
            0.55
        } else {
            0.6
        };
        gpui::Rgba::from(gpui::hsla(hue, sat, light, 1.0))
    }
}

/// How bright a side of a block is (light from above, front right).
pub fn side_light(side: Side) -> f32 {
    match side {
        Side::Top => 1.0,
        Side::Front => 0.8,
        Side::Right => 0.68,
        Side::Back => 0.6,
        Side::Left => 0.55,
    }
}

/// `c` darkened to `light` (0…1).
pub fn shade(c: Rgba, light: f32) -> Rgba {
    Rgba { r: c.r * light, g: c.g * light, b: c.b * light, a: c.a }
}

/// `c` faded towards `horizon` with the distance `dist`.
pub fn fog(c: Rgba, horizon: Rgba, dist: f32) -> Rgba {
    let t = ((dist - FOG_START) / (DRAW_DISTANCE - FOG_START)).clamp(0.0, 1.0);
    mix(c, horizon, t)
}
