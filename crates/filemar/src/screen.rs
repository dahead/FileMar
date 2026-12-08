//! Places on the screen as filemar processes tell each other about them: a point (where dragged tabs hover or were
//! dropped) and a window's rectangle, both in logical pixels. Their sent forms are the plain numbers (`[x, y]`,
//! `[x, y, width, height]`), so processes of other versions still understand them.

use gpui::{Bounds, Pixels, Point, point, px};
use serde::{Deserialize, Serialize};

/// A point on the screen (logical pixels).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "(f32, f32)", into = "(f32, f32)")]
pub(crate) struct ScreenPoint {
    pub(crate) x: f32,
    pub(crate) y: f32,
}

impl ScreenPoint {
    /// The point moved by `dx`, `dy`.
    pub(crate) fn offset(self, dx: f32, dy: f32) -> ScreenPoint {
        ScreenPoint { x: self.x + dx, y: self.y + dy }
    }
}

impl From<(f32, f32)> for ScreenPoint {
    fn from((x, y): (f32, f32)) -> Self {
        ScreenPoint { x, y }
    }
}

impl From<ScreenPoint> for (f32, f32) {
    fn from(p: ScreenPoint) -> Self {
        (p.x, p.y)
    }
}

impl From<Point<Pixels>> for ScreenPoint {
    fn from(p: Point<Pixels>) -> Self {
        ScreenPoint { x: f32::from(p.x), y: f32::from(p.y) }
    }
}

impl From<ScreenPoint> for Point<Pixels> {
    fn from(p: ScreenPoint) -> Self {
        point(px(p.x), px(p.y))
    }
}

/// A window's rectangle on the screen (logical pixels, rounded).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "[i32; 4]", into = "[i32; 4]")]
pub(crate) struct ScreenRect {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: i32,
    pub(crate) height: i32,
}

impl ScreenRect {
    /// The rectangle of window bounds `b`.
    pub(crate) fn of(b: Bounds<Pixels>) -> ScreenRect {
        let v = |p: Pixels| f32::from(p).round() as i32;
        ScreenRect { x: v(b.origin.x), y: v(b.origin.y), width: v(b.size.width), height: v(b.size.height) }
    }

    pub(crate) fn contains(&self, p: ScreenPoint) -> bool {
        let (x, y) = (self.x as f32, self.y as f32);
        p.x >= x && p.y >= y && p.x < x + self.width as f32 && p.y < y + self.height as f32
    }
}

impl From<[i32; 4]> for ScreenRect {
    fn from([x, y, width, height]: [i32; 4]) -> Self {
        ScreenRect { x, y, width, height }
    }
}

impl From<ScreenRect> for [i32; 4] {
    fn from(r: ScreenRect) -> Self {
        [r.x, r.y, r.width, r.height]
    }
}
