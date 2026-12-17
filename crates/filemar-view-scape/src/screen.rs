//! Screen points of the projection as GPUI and window geometry: the one place a projected point ([`P2`]) becomes a
//! GPUI point or a [`V2`], and convex polygons of them one path ([`Shapes`]).

use crate::model::P2;
use filemar_ui_base::geom::{V2, v2};
use gpui::{PathBuilder, Pixels, Rgba, Window, point, px};

/// The projected point `p` as a GPUI point.
pub(crate) fn pp(p: P2) -> gpui::Point<Pixels> {
    point(px(p[0]), px(p[1]))
}

/// The projected point `p` as a window point.
pub(crate) fn v2_of(p: P2) -> V2 {
    v2(p[0], p[1])
}

/// Convex polygons painted together as one path in one color (GPUI's cost is per primitive). Each is added turning
/// the same way, so where two overlap the path's nonzero fill covers both instead of cutting the overlap out.
#[derive(Default)]
pub(crate) struct Shapes(Option<PathBuilder>);

impl Shapes {
    /// Adds the convex polygon `pts`; fewer than three points add nothing.
    pub(crate) fn add(&mut self, pts: &[P2]) {
        if pts.len() < 3 {
            return;
        }
        let twice_area: f32 = (0..pts.len())
            .map(|i| {
                let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum();
        let mut points: Vec<_> = pts.iter().map(|&p| pp(p)).collect();
        if twice_area < 0.0 {
            points.reverse();
        }
        self.0.get_or_insert_with(PathBuilder::fill).add_polygon(&points, true);
    }

    pub(crate) fn paint(self, window: &mut Window, color: Rgba) {
        if let Some(path) = self.0.and_then(|builder| builder.build().ok()) {
            window.paint_path(path, color);
        }
    }
}

/// A convex polygon as one path.
pub(crate) fn fill(window: &mut Window, pts: &[P2], color: Rgba) {
    let mut shapes = Shapes::default();
    shapes.add(pts);
    shapes.paint(window, color);
}
