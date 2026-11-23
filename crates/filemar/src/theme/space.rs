//! Sizes, durations and colors of the space views (icicle, treemap, sunburst; `list/space`). Files take the hue of
//! their class as in the landscape, folders Explorer's folder yellow (or their folder color), lighter the deeper they
//! lie, the smaller files a quiet gray. Text on a bar is dark or light by the bar's lightness.

use super::scape::class_color;
use super::{Palette, mix};
use filemar_core::scape::class::FileClass;
use gpui::{Rgba, hsla};

/// Space around the chart.
pub const MARGIN: f32 = 8.0;
/// The icicle's row height (with the gap below a bar), and the gap between two bars.
pub const ROW: f32 = 26.0;
pub const GAP: f32 = 1.0;
/// Rows the icicle shows at least (more where the height allows).
pub const LEVELS_MIN: u16 = 6;
/// Narrower bars are not drawn one by one but summed into their parent's tail.
pub const BAR_MIN: f32 = 2.0;
/// A bar shows its name from this width on, and its size too where the name leaves this much room.
pub const TEXT_MIN: f32 = 28.0;
pub const SIZE_ROOM: f32 = 24.0;
/// Space between a bar's edge and its text.
pub const TEXT_PAD: f32 = 6.0;
/// Corner radius of a bar.
pub const RADIUS: f32 = 3.0;
/// Width of the selection's and the keyboard focus's outline.
pub const OUTLINE: f32 = 2.0;
/// The glide into a folder and back out (seconds).
pub const GLIDE: f32 = 0.22;
/// Zoom factor of one wheel notch or one Ctrl+Plus step along a row, and how far the view zooms in at most (the
/// focus folder's width times this).
pub const ZOOM_STEP: f64 = 1.25;
pub const ZOOM_MAX: f64 = 1.0e6;
/// Pixels a wheel notch pans the zoomed row.
pub const WHEEL_STEP: f32 = 60.0;
/// The least width of the rename field over a bar.
pub const RENAME_MIN: f32 = 200.0;
/// The treemap: levels of folders opened below the focus, a folder's name strip and the frame around its children,
/// the least side of a folder that is opened and the least area of a child that is drawn.
pub const TREEMAP_LEVELS: u16 = 4;
pub const STRIP: f32 = 18.0;
pub const FRAME: f32 = 2.0;
pub const OPEN_MIN: f32 = 40.0;
pub const AREA_MIN: f32 = 12.0;
/// A treemap tile shows its size below its name from this height on.
pub const TWO_LINES: f32 = 36.0;
/// The cushion of a treemap tile: how much lighter its top left and darker its bottom right are.
pub const CUSHION_LIGHT: f32 = 0.22;
pub const CUSHION_DARK: f32 = 0.14;
/// The sunburst: rings around the center disc (which is as wide as one ring), the least angle of an arc (narrower
/// ones are summed into a gray rest arc) and the angle one straight piece of an arc's edge spans (radians).
pub const RINGS: u16 = 5;
pub const ARC_MIN: f32 = std::f32::consts::TAU / 360.0;
pub const ARC_STEP: f32 = std::f32::consts::TAU / 180.0;
/// The sunburst's side list: its share of the view's width and its least and largest width, the least width left
/// for the chart beside it (narrower views show no list), the gap between chart and list, a row's height, the color
/// swatch's side and the size bar's height.
pub const LIST_SHARE: f32 = 0.3;
pub const LIST_MIN: f32 = 220.0;
pub const LIST_MAX: f32 = 380.0;
pub const CHART_MIN: f32 = 260.0;
pub const LIST_GAP: f32 = 12.0;
pub const LIST_ROW: f32 = 28.0;
pub const SWATCH: f32 = 10.0;
pub const SIZE_BAR: f32 = 3.0;

pub struct SpaceColors {
    pub ground: Rgba,
    /// The sunburst side list's dividers and its size bars' track.
    pub divider: Rgba,
    pub track: Rgba,
    pub folder: Rgba,
    pub smaller: Rgba,
    pub selected: Rgba,
    pub hover: Rgba,
    pub focus_ring: Rgba,
    pub text_dim: Rgba,
    dark: bool,
}

impl SpaceColors {
    pub fn new(p: &Palette) -> SpaceColors {
        let white = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
        let folder_light = if p.dark { 0.5 } else { 0.62 };
        SpaceColors {
            ground: p.content,
            divider: p.divider,
            track: mix(p.content, p.text, 0.08),
            // Explorer's folder yellow, which no file class comes near.
            folder: Rgba::from(hsla(0.115, 0.72, folder_light, 1.0)),
            smaller: mix(p.content, p.text_tertiary, 0.45),
            selected: if p.dark { mix(p.accent, white, 0.25) } else { p.accent },
            hover: if p.dark { Rgba { a: 0.16, ..white } } else { Rgba { a: 0.3, ..white } },
            focus_ring: p.text,
            text_dim: p.text_secondary,
            dark: p.dark,
        }
    }

    /// A file of `class`.
    pub fn file(&self, class: FileClass) -> Rgba {
        class_color(class, self.dark)
    }

    /// A folder `depth` levels below the focus, in its folder color if it has one.
    pub fn folder(&self, depth: u16, color: Option<Rgba>) -> Rgba {
        let base = color.unwrap_or(self.folder);
        mix(base, self.ground, (f32::from(depth) * 0.08).min(0.4))
    }

    /// Text that reads on `fill`.
    pub fn text_on(&self, fill: Rgba) -> Rgba {
        let light = 0.299 * fill.r + 0.587 * fill.g + 0.114 * fill.b;
        if light > 0.55 { Rgba { r: 0.1, g: 0.1, b: 0.1, a: 1.0 } } else { Rgba { r: 0.97, g: 0.97, b: 0.97, a: 1.0 } }
    }
}
