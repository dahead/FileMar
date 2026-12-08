//! Text on a plate, so it reads on any background of a drawn world: the plate's colors ([`Plate`]), its lines
//! ([`PlateLine`]) and its painter.

use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Painter, Size};
use gpui::Rgba;

/// The space between a plate's edge and its text.
pub const PAD: f32 = 5.0;
pub const RADIUS: f32 = 4.0;

/// The colors of text on a plate: the plate's fill, bright and dim text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plate {
    pub fill: Rgba,
    pub text: Rgba,
    pub dim: Rgba,
}

impl Plate {
    /// Black and white with a solid plate, for the views' high-contrast setting.
    pub const HIGH_CONTRAST: Plate = Plate {
        fill: Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 },
        text: Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
        dim: Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
    };
}

/// A line of text on a plate.
#[derive(Clone, Copy)]
pub struct PlateLine<'a> {
    text: &'a str,
    size: Size,
    color: Rgba,
}

impl<'a> PlateLine<'a> {
    pub fn new(text: &'a str, size: Size, color: Rgba) -> Self {
        Self { text, size, color }
    }
}

/// Which side of its anchor point a plate lies on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlateSide {
    /// The plate's bottom edge is on the point.
    Above,
    /// The plate's top edge is on the point.
    Below,
}

/// Paints `lines` on a plate of color `fill`, centered on `at` across and on `side` of it, the lines cut to `max`
/// wide; returns the plate.
pub fn paint_plate(pt: &mut Painter, at: V2, lines: &[PlateLine<'_>], fill: Rgba, side: PlateSide, max: f32) -> Rect {
    let mut shaped = Vec::with_capacity(lines.len());
    let (mut w, mut h) = (0.0f32, 0.0f32);
    for line in lines {
        let (shape, _) = pt.name_line_in(line.text, line.size, line.color, max);
        w = w.max(f32::from(shape.width()));
        let lh = pt.line_height(line.size);
        h += lh;
        shaped.push((shape, line.size, lh));
    }
    let size = v2(w + 2.0 * PAD, h + PAD);
    let top = match side {
        PlateSide::Above => at.y - size.y,
        PlateSide::Below => at.y,
    };
    let r = Rect::from_min_size(v2(at.x - size.x / 2.0, top), size);
    pt.rect(r, RADIUS, fill);
    let mut y = r.top() + PAD / 2.0;
    for (shape, size, lh) in shaped {
        let x = r.center().x - f32::from(shape.width()) / 2.0;
        pt.line(&shape, x, y + lh / 2.0, size);
        y += lh;
    }
    r
}
