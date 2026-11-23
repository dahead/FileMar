//! Colors and sizes of the 3D landscape view (`list/scape`): the ground, sky and platforms come from the
//! palette, so every theme gets its own landscape; file classes keep their hues and take the palette's brightness.

use super::Palette;
use super::mix;
use filemar_core::scape::class::FileClass;
use filemar_core::scape::project::Side;
use filemar_core::scape::sky::Daylight;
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
/// Ground grid: line spacing, and the rings around the camera (outer distance on the ground, every how many lines
/// are drawn there) out to the draw distance, each one path in its own fog color.
pub const GRID_SPACING: f32 = 4.0;
pub const GRID_RINGS: [(f32, i32); 5] = [(40.0, 1), (80.0, 1), (130.0, 1), (190.0, 2), (DRAW_DISTANCE, 4)];
/// Lines on the ground are fogged in this many steps (one path each); a line is cut into pieces of at most this
/// length for that.
pub const FOG_BANDS: usize = 6;
pub const LINK_PIECE: f32 = 12.0;
/// Line widths (pixels): the grid, the links, the road under the pointer and the chosen road.
pub const GRID_WIDTH: f32 = 1.0;
pub const LINK_WIDTH: f32 = 2.0;
pub const ROAD_HOVER_WIDTH: f32 = 3.0;
pub const ROAD_WIDTH: f32 = 4.0;
/// How close (pixels) the pointer must be to a line to pick its road.
pub const ROAD_PICK_PIXELS: f32 = 6.0;
/// Walking speed (units per second), the factor with Shift, and the turn per pixel of mouse movement (radians).
pub const WALK_SPEED: f32 = 12.0;
pub const SPRINT_FACTOR: f32 = 3.5;
pub const LOOK_PER_PIXEL: f32 = 0.004;
/// Distance one wheel notch (or one zoom step) moves the camera.
pub const WHEEL_STEP: f32 = 3.0;
/// Duration of a camera flight (seconds; zero with reduced motion).
pub const FLIGHT: f32 = 0.45;
/// Duration of the flight into a subfolder or out to a parent folder.
pub const ARRIVAL: f32 = 0.7;
/// The FSN view's ride along a wire: its duration at least, per unit of the way, and at most (seconds).
pub const TRAVEL_BASE: f32 = 0.45;
pub const TRAVEL_PER_UNIT: f32 = 0.012;
pub const TRAVEL_MAX: f32 = 1.4;
/// How long the FSN view's tree glides into its new layout after a prune (seconds).
pub const PRUNE_GLIDE: f32 = 0.25;
/// The FSN view's light cones: how high above its object a cone starts, the radius of its spot around a box,
/// the points of a spot's rim, how many are drawn at most, and how much brighter a lit box gets.
pub const CONE_HEIGHT: f32 = 12.0;
pub const CONE_RADIUS: f32 = 0.95;
pub const CONE_SEGMENTS: usize = 16;
pub const MAX_CONES: usize = 64;
pub const CONE_LIT: f32 = 0.3;
/// How far a platform rises while a drag hovers over it (world units).
pub const DROP_RISE: f32 = 0.5;
/// Search beams: how high they reach above their block (world units), the narrowest a beam's core gets (pixels),
/// its width in the world, the glow around it, and how many are drawn at most.
pub const BEAM_HEIGHT: f32 = 70.0;
pub const BEAM_MIN_PIXELS: f32 = 1.5;
pub const BEAM_WIDTH: f32 = 0.3;
pub const BEAM_GLOW: f32 = 3.0;
pub const MAX_BEAMS: usize = 3000;
/// How much of its color an item loses with a full patina, and how much dust it takes on.
const PATINA_GRAY: f32 = 0.75;
const PATINA_DUST: f32 = 0.3;
/// The FSN view's age colors: the hue of the newest, how far the hue turns down to the oldest, the saturation.
const AGE_HUE_NEW: f32 = 0.15;
const AGE_HUE_SPAN: f32 = 0.53;
const AGE_SATURATION: f32 = 0.75;
/// How far the hinterland (the parent folder and the siblings) fades towards the horizon.
pub const HINTERLAND_FADE: f32 = 0.45;
/// How far the FSN view's search fades what neither matches nor leads to a match towards the horizon.
pub const SEARCH_FADE: f32 = 0.75;
/// The lit trail: its line width (pixels) and its glow around it (a factor of the width).
pub const TRAIL_WIDTH: f32 = 2.5;
pub const TRAIL_GLOW: f32 = 3.0;
/// Folder steps the trail of a tab remembers at most.
pub const TRAIL_MAX: usize = 256;
/// Contact shadows: how far a block's shadow reaches beyond it on each side, and how far it falls back and left
/// (world units; the light comes from above front right).
pub const SHADOW_SPREAD: f32 = 0.08;
pub const SHADOW_FALL: f32 = 0.22;
/// Stars in the whole sky.
pub const STARS: u32 = 480;
/// The watcher's changes: how long a new block grows, a deleted one sinks and a moved one glides into its folder
/// (seconds), how many of one batch move at most, and how long a drop names the folder a move went to.
pub const LIVE_GROW: f32 = 0.5;
pub const LIVE_SINK: f32 = 0.55;
pub const LIVE_GLIDE: f32 = 1.1;
pub const LIVE_MAX: usize = 48;
pub const LIVE_DROP_HINT: f64 = 5.0;
/// Size of a gliding block (a factor of a file block) and how high it floats over the road.
pub const GLIDE_SIZE: f32 = 0.6;
pub const GLIDE_LIFT: f32 = 0.6;
/// The FSN view's overview map: its longer side at most, and at most this share of the view's shorter side, its
/// shorter side at least, its distance from the view's corner, the padding around the tree, its corner radius, how
/// far (pixels) a click may miss a platform, the width of its wires, the smallest mark of a platform, a match, the
/// current object (and the width of its frame) and the camera, and the length of the camera's view cone (world
/// units).
pub const MAP_MAX: f32 = 200.0;
pub const MAP_SHARE: f32 = 0.4;
pub const MAP_MIN_SIDE: f32 = 80.0;
pub const MAP_MARGIN: f32 = 12.0;
pub const MAP_PAD: f32 = 8.0;
pub const MAP_RADIUS: f32 = 6.0;
pub const MAP_HIT_PIXELS: f32 = 4.0;
pub const MAP_LINE: f32 = 1.0;
pub const MAP_PLATFORM_MIN: f32 = 1.5;
pub const MAP_MATCH: f32 = 3.0;
pub const MAP_CURRENT: f32 = 5.0;
pub const MAP_CURRENT_WIDTH: f32 = 1.5;
pub const MAP_CAMERA: f32 = 5.0;
pub const MAP_VIEW_LENGTH: f32 = 80.0;
/// The FSN view's states: how opaque a hidden object's glass is and its edges, the width (pixels) of a link's
/// edges, of a cut item's wireframe and of a pedestal's red rim without access.
pub const GLASS: f32 = 0.28;
pub const GLASS_EDGE: f32 = 0.6;
pub const SHELL_WIDTH: f32 = 1.5;
pub const WIRE_WIDTH: f32 = 1.0;
pub const RIM_WIDTH: f32 = 2.0;
/// Tag rings around a foot: the first one's distance from a box and the step to the next, the same around a
/// pedestal, how far above the ground they lie, their width (pixels) and how many are drawn at most.
pub const RING_GAP: f32 = 0.08;
pub const RING_STEP: f32 = 0.08;
pub const PEDESTAL_RING_GAP: f32 = 0.25;
pub const PEDESTAL_RING_STEP: f32 = 0.2;
pub const RING_LIFT: f32 = 0.02;
pub const RING_WIDTH: f32 = 1.5;
pub const MAX_RINGS: u32 = 3;
/// The ragged row at the back of a pedestal with more entries than placed: the distance between its stubs, a
/// stub's side, its distance from the pedestal's back and sides, the lowest and highest stub, how many stand at most
/// and how wide (pixels) the pedestal must be on the screen to show them.
pub const RAGGED_PITCH: f32 = 0.7;
pub const RAGGED_SIZE: f32 = 0.4;
pub const RAGGED_BACK: f32 = 0.2;
pub const RAGGED_INSET: f32 = 0.3;
pub const RAGGED_LOW: f32 = 0.1;
pub const RAGGED_HIGH: f32 = 0.5;
pub const RAGGED_MAX: usize = 16;
pub const RAGGED_MIN_PIXELS: f32 = 40.0;
/// A dashed wire (to a link or another file system): the length of a dash and of a dash with its gap.
pub const DASH: f32 = 0.6;
pub const DASH_PERIOD: f32 = 1.0;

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
    /// The road under the pointer and the chosen road.
    pub road_hover: Rgba,
    pub road: Rgba,
    pub platform: Rgba,
    /// A folder whose contents were not read.
    pub platform_unread: Rgba,
    pub label_bg: Rgba,
    pub label_text: Rgba,
    pub accent: Rgba,
    /// What old items fade towards.
    pub dust: Rgba,
    /// A search beam's core, its upper part and its glow.
    pub beam: Rgba,
    pub beam_upper: Rgba,
    pub beam_glow: Rgba,
    /// The lit trail and its glow.
    pub trail: Rgba,
    pub trail_glow: Rgba,
    /// Contact shadows on the platforms.
    pub shadow: Rgba,
    /// The FSN view's light cones and their spots, and those of the cursor item.
    pub cone: Rgba,
    pub spot: Rgba,
    pub cone_strong: Rgba,
    pub spot_strong: Rgba,
    /// The FSN view's overview map: its panel and rim, a platform, a platform faded by the search, the wires, the
    /// camera's view cone.
    pub map_bg: Rgba,
    pub map_rim: Rgba,
    pub map_platform: Rgba,
    pub map_faded: Rgba,
    pub map_link: Rgba,
    pub map_view: Rgba,
    /// The FSN view's pedestals without access and their rim, those of another file system, and the stubs of the
    /// ragged row of a pedestal with more entries than placed.
    pub denied: Rgba,
    pub denied_rim: Rgba,
    pub foreign: Rgba,
    pub ragged: Rgba,
    /// Stars, and how bright they are as a whole (0: none, by day).
    pub star: Rgba,
    pub stars: f32,
    dark: bool,
}

impl ScapeColors {
    /// The colors of palette `p` in the light of `day`: the dark theme is always a starry night (with a warm
    /// horizon at dawn and dusk), the light theme follows the clock from day to twilight to a night with faint
    /// stars. The horizon is also the fog's color, so everything far takes on the light of the hour.
    pub fn new(p: &Palette, day: Daylight) -> ScapeColors {
        let black = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
        let white = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
        let (deep, far) = if p.dark { (black, white) } else { (white, black) };
        let ground = mix(p.content, deep, 0.25);
        let (mut sky_top, mut horizon) = (mix(p.window, deep, 0.35), mix(p.content, p.accent, 0.18));
        let glow = Rgba { r: 1.0, g: 0.62, b: 0.38, a: 1.0 };
        let stars = if p.dark {
            sky_top = mix(sky_top, Rgba { r: 0.02, g: 0.03, b: 0.08, a: 1.0 }, 0.5 * day.night);
            horizon = mix(horizon, glow, 0.14 * day.twilight);
            1.0 - 0.5 * day.twilight * (1.0 - day.night)
        } else {
            let night_top = Rgba { r: 0.17, g: 0.21, b: 0.36, a: 1.0 };
            let night_horizon = Rgba { r: 0.5, g: 0.55, b: 0.68, a: 1.0 };
            sky_top = mix(
                mix(sky_top, night_top, 0.6 * day.night),
                Rgba { r: 0.55, g: 0.45, b: 0.62, a: 1.0 },
                0.3 * day.twilight,
            );
            horizon = mix(mix(horizon, night_horizon, 0.3 * day.night), glow, 0.3 * day.twilight);
            0.7 * day.night
        };
        // Warm white light in the dark, a light of the accent's hue on a light ground (white would not show).
        let light = if p.dark { mix(white, p.accent, 0.2) } else { mix(p.accent, white, 0.25) };
        let (cone, spot) = if p.dark { (0.1, 0.32) } else { (0.14, 0.38) };
        ScapeColors {
            cone: Rgba { a: cone, ..light },
            spot: Rgba { a: spot, ..light },
            cone_strong: Rgba { a: cone * 1.9, ..light },
            spot_strong: Rgba { a: (spot * 1.7).min(0.75), ..light },
            sky_top,
            horizon,
            ground,
            grid: mix(ground, p.accent, 0.28),
            link: mix(p.accent, far, 0.15),
            road_hover: mix(p.accent, far, 0.35),
            road: mix(p.accent, far, 0.6),
            platform: mix(mix(p.layer, far, 0.22), p.accent, 0.12),
            platform_unread: mix(mix(p.layer, far, 0.15), Rgba { r: 0.85, g: 0.55, b: 0.2, a: 1.0 }, 0.35),
            label_bg: Rgba { a: 0.72, ..mix(p.content, deep, 0.4) },
            map_bg: Rgba { a: 0.82, ..mix(p.content, deep, 0.45) },
            map_rim: Rgba { a: 0.5, ..mix(p.content, far, 0.3) },
            map_platform: mix(mix(p.layer, far, 0.45), p.accent, 0.2),
            map_faded: Rgba { a: 0.35, ..mix(p.layer, far, 0.3) },
            map_link: Rgba { a: 0.55, ..mix(p.accent, far, 0.15) },
            map_view: Rgba { a: 0.22, ..p.accent },
            denied: mix(p.layer, black, if p.dark { 0.6 } else { 0.7 }),
            denied_rim: Rgba { r: 0.92, g: 0.22, b: 0.2, a: 1.0 },
            foreign: mix(mix(p.layer, far, 0.2), Rgba { r: 0.3, g: 0.62, b: 0.66, a: 1.0 }, 0.5),
            ragged: mix(p.layer, far, 0.4),
            label_text: p.text,
            accent: p.accent,
            dust: if p.dark {
                Rgba { r: 0.42, g: 0.39, b: 0.35, a: 1.0 }
            } else {
                Rgba { r: 0.66, g: 0.62, b: 0.56, a: 1.0 }
            },
            beam: mix(p.accent, white, 0.55),
            beam_upper: Rgba { a: 0.45, ..mix(p.accent, white, 0.4) },
            beam_glow: Rgba { a: 0.16, ..mix(p.accent, white, 0.3) },
            trail: Rgba { a: 0.85, ..mix(p.accent, Rgba { r: 1.0, g: 0.85, b: 0.55, a: 1.0 }, 0.55) },
            trail_glow: Rgba { a: 0.14, ..mix(p.accent, Rgba { r: 1.0, g: 0.85, b: 0.55, a: 1.0 }, 0.4) },
            shadow: Rgba { a: if p.dark { 0.38 } else { 0.22 }, ..black },
            star: if p.dark { Rgba { r: 0.92, g: 0.94, b: 1.0, a: 1.0 } } else { white },
            stars,
            dark: p.dark,
        }
    }

    /// The color of a file box in the FSN view by its age (its patina, 0 = now … 1 = years ago), as in the original:
    /// the newest bright yellow, then orange, red, magenta and violet down to a deep blue for the oldest.
    pub fn age(&self, patina: f32) -> Rgba {
        let t = patina.clamp(0.0, 1.0);
        let hue = (AGE_HUE_NEW - t * AGE_HUE_SPAN).rem_euclid(1.0);
        let (new, old) = if self.dark { (0.62, 0.42) } else { (0.56, 0.4) };
        gpui::Rgba::from(gpui::hsla(hue, AGE_SATURATION, new + (old - new) * t, 1.0))
    }

    /// The color of a file block of `class`.
    pub fn file(&self, class: FileClass) -> Rgba {
        class_color(class, self.dark)
    }
}

/// The color of a file of `class` in the landscape and the space views (`dark`: on a dark ground).
pub fn class_color(class: FileClass, dark: bool) -> Rgba {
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
    } else if dark {
        0.55
    } else {
        0.6
    };
    gpui::Rgba::from(gpui::hsla(hue, sat, light, 1.0))
}

/// `c` aged by `patina` (0…1): grayer and dustier, keeping enough of its hue to stay recognizable.
pub fn patina(c: Rgba, patina: f32, dust: Rgba) -> Rgba {
    if patina <= 0.0 {
        return c;
    }
    let gray = c.r * 0.3 + c.g * 0.59 + c.b * 0.11;
    let grayed = mix(c, Rgba { r: gray, g: gray, b: gray, a: c.a }, patina * PATINA_GRAY);
    mix(grayed, dust, patina * PATINA_DUST)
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
    mix(c, horizon, fog_amount(dist))
}

/// How far (0…1) the fog has faded things at distance `dist`.
pub fn fog_amount(dist: f32) -> f32 {
    ((dist - FOG_START) / (DRAW_DISTANCE - FOG_START)).clamp(0.0, 1.0)
}
