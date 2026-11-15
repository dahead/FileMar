//! The hit areas of a painted display list, in the canvas's coordinates: the shape of each item that has a hit
//! (a line's within a few pixels), cut by the clips around it. The topmost item under a point answers.

/// How close to a line the pointer counts as on it, at least.
const LINE_SLACK: f32 = 3.0;

/// A rectangle in the canvas's coordinates.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Area {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }

    /// The part both cover (an empty area when none).
    pub fn intersect(&self, o: &Area) -> Area {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        let (r, b) = ((self.x + self.w).min(o.x + o.w), (self.y + self.h).min(o.y + o.h));
        Area { x, y, w: (r - x).max(0.0), h: (b - y).max(0.0) }
    }

    /// The smallest area around both.
    pub fn union(&self, o: &Area) -> Area {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        let (r, b) = ((self.x + self.w).max(o.x + o.w), (self.y + self.h).max(o.y + o.h));
        Area { x, y, w: r - x, h: b - y }
    }

    /// The smallest area around `points`.
    pub fn around(points: &[[f32; 2]]) -> Area {
        let (mut l, mut t, mut r, mut b) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for [x, y] in points {
            (l, t, r, b) = (l.min(*x), t.min(*y), r.max(*x), b.max(*y));
        }
        if points.is_empty() { Area::default() } else { Area { x: l, y: t, w: r - l, h: b - t } }
    }
}

/// The shape of an item.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Shape {
    Rect(Area),
    /// A filled polygon's corners.
    Polygon(Vec<[f32; 2]>),
    /// A line's points and half its width.
    Line(Vec<[f32; 2]>, f32),
}

/// One item's hit area.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct HitArea {
    /// The item's index in the list.
    pub item: usize,
    pub shape: Shape,
    /// The clips around it, joined; `None`: none.
    pub clip: Option<Area>,
}

impl HitArea {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        if self.clip.is_some_and(|c| !c.contains(x, y)) {
            return false;
        }
        match &self.shape {
            Shape::Rect(a) => a.contains(x, y),
            Shape::Polygon(points) => inside(points, x, y),
            Shape::Line(points, half) => {
                let near = half.max(LINE_SLACK);
                points.windows(2).any(|s| distance(s[0], s[1], x, y) <= near)
            }
        }
    }

    /// The rectangle around the shape (within its clip).
    pub fn bounds(&self) -> Area {
        let around = match &self.shape {
            Shape::Rect(a) => *a,
            Shape::Polygon(points) => Area::around(points),
            Shape::Line(points, half) => {
                let a = Area::around(points);
                Area { x: a.x - half, y: a.y - half, w: a.w + 2.0 * half, h: a.h + 2.0 * half }
            }
        };
        self.clip.map_or(around, |c| around.intersect(&c))
    }
}

/// The topmost area under (x, y): the one painted last.
pub(super) fn topmost(hits: &[HitArea], x: f32, y: f32) -> Option<&HitArea> {
    hits.iter().rev().find(|h| h.contains(x, y))
}

/// Whether (x, y) lies inside the polygon (even-odd rule).
fn inside(points: &[[f32; 2]], x: f32, y: f32) -> bool {
    let mut inside = false;
    let mut j = points.len().wrapping_sub(1);
    for (i, &[xi, yi]) in points.iter().enumerate() {
        let [xj, yj] = points[j];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// The distance of (x, y) from the segment a–b.
fn distance(a: [f32; 2], b: [f32; 2], x: f32, y: f32) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = dx * dx + dy * dy;
    let t = if len > 0.0 { (((x - a[0]) * dx + (y - a[1]) * dy) / len).clamp(0.0, 1.0) } else { 0.0 };
    let (px, py) = (a[0] + t * dx - x, a[1] + t * dy - y);
    (px * px + py * py).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(item: usize, shape: Shape, clip: Option<Area>) -> HitArea {
        HitArea { item, shape, clip }
    }

    #[test]
    fn the_topmost_shape_under_a_point_answers_within_its_clip() {
        let square = Area { x: 0.0, y: 0.0, w: 10.0, h: 10.0 };
        let triangle = vec![[0.0, 0.0], [10.0, 0.0], [0.0, 10.0]];
        let hits = [
            area(0, Shape::Rect(square), None),
            area(1, Shape::Polygon(triangle), None),
            area(2, Shape::Line(vec![[0.0, 20.0], [20.0, 20.0]], 0.5), None),
            area(3, Shape::Rect(Area { x: 30.0, ..square }), Some(Area { x: 30.0, y: 0.0, w: 2.0, h: 2.0 })),
        ];
        let at = |x, y| topmost(&hits, x, y).map(|h| h.item);
        assert_eq!(at(2.0, 2.0), Some(1), "the triangle lies over the square");
        assert_eq!(at(8.0, 8.0), Some(0), "outside the triangle, inside the square");
        assert_eq!(at(10.0, 22.0), Some(2), "near the line");
        assert_eq!(at(10.0, 25.0), None);
        assert_eq!((at(31.0, 1.0), at(35.0, 5.0)), (Some(3), None), "cut by its clip");
        assert_eq!(hits[3].bounds(), Area { x: 30.0, y: 0.0, w: 2.0, h: 2.0 });
    }

    #[test]
    fn the_union_of_two_areas_covers_both() {
        let (a, b) = (Area { x: 0.0, y: 0.0, w: 2.0, h: 2.0 }, Area { x: 5.0, y: -1.0, w: 1.0, h: 1.0 });
        assert_eq!(a.union(&b), Area { x: 0.0, y: -1.0, w: 6.0, h: 3.0 });
    }
}
