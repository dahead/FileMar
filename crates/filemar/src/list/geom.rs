//! Small f32 geometry for the list's own painting: positions
//! and sizes in logical pixels, converted to GPUI's `Bounds<Pixels>` only when painting.

use gpui::{Bounds, Pixels, Point, point, px, size};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct V2 {
    pub(crate) x: f32,
    pub(crate) y: f32,
}

pub(super) const fn v2(x: f32, y: f32) -> V2 {
    V2 { x, y }
}

impl V2 {
    pub(super) const ZERO: V2 = v2(0.0, 0.0);

    pub(super) fn from_point(p: Point<Pixels>) -> V2 {
        v2(f32::from(p.x), f32::from(p.y))
    }

    pub(super) fn to_point(self) -> Point<Pixels> {
        point(px(self.x), px(self.y))
    }
}

impl std::ops::Add for V2 {
    type Output = V2;
    fn add(self, o: V2) -> V2 {
        v2(self.x + o.x, self.y + o.y)
    }
}

impl std::ops::Sub for V2 {
    type Output = V2;
    fn sub(self, o: V2) -> V2 {
        v2(self.x - o.x, self.y - o.y)
    }
}

impl std::ops::Mul<f32> for V2 {
    type Output = V2;
    fn mul(self, f: f32) -> V2 {
        v2(self.x * f, self.y * f)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Rect {
    pub(crate) min: V2,
    pub(crate) max: V2,
}

impl Rect {
    pub(super) fn from_min_size(min: V2, s: V2) -> Rect {
        Rect { min, max: min + s }
    }

    pub(super) fn from_min_max(min: V2, max: V2) -> Rect {
        Rect { min, max }
    }

    pub(super) fn from_two_pos(a: V2, b: V2) -> Rect {
        Rect { min: v2(a.x.min(b.x), a.y.min(b.y)), max: v2(a.x.max(b.x), a.y.max(b.y)) }
    }

    pub(super) fn from_center_size(c: V2, s: V2) -> Rect {
        Rect::from_min_size(c - s * 0.5, s)
    }

    pub(super) fn from_bounds(b: Bounds<Pixels>) -> Rect {
        Rect::from_min_size(V2::from_point(b.origin), v2(f32::from(b.size.width), f32::from(b.size.height)))
    }

    pub(super) fn bounds(self) -> Bounds<Pixels> {
        Bounds::new(self.min.to_point(), size(px(self.width()), px(self.height())))
    }

    pub(super) fn width(&self) -> f32 {
        self.max.x - self.min.x
    }

    pub(super) fn height(&self) -> f32 {
        self.max.y - self.min.y
    }

    pub(super) fn size(&self) -> V2 {
        self.max - self.min
    }

    pub(super) fn left(&self) -> f32 {
        self.min.x
    }

    pub(super) fn right(&self) -> f32 {
        self.max.x
    }

    pub(super) fn top(&self) -> f32 {
        self.min.y
    }

    pub(super) fn bottom(&self) -> f32 {
        self.max.y
    }

    pub(super) fn center(&self) -> V2 {
        (self.min + self.max) * 0.5
    }

    pub(super) fn contains(&self, p: V2) -> bool {
        p.x >= self.min.x && p.x <= self.max.x && p.y >= self.min.y && p.y <= self.max.y
    }

    pub(super) fn intersects(&self, o: Rect) -> bool {
        self.min.x <= o.max.x && o.min.x <= self.max.x && self.min.y <= o.max.y && o.min.y <= self.max.y
    }

    pub(super) fn intersect(&self, o: Rect) -> Rect {
        Rect {
            min: v2(self.min.x.max(o.min.x), self.min.y.max(o.min.y)),
            max: v2(self.max.x.min(o.max.x), self.max.y.min(o.max.y)),
        }
    }

    pub(super) fn is_positive(&self) -> bool {
        self.width() > 0.0 && self.height() > 0.0
    }

    pub(super) fn translate(&self, d: V2) -> Rect {
        Rect { min: self.min + d, max: self.max + d }
    }

    pub(super) fn shrink2(&self, d: V2) -> Rect {
        Rect { min: self.min + d, max: self.max - d }
    }
}
