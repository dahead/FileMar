//! Screen points of the projection as GPUI and window geometry: the one place a projected point ([`P2`]) becomes a
//! GPUI point or a [`V2`], and a convex polygon of them one path.

use crate::model::P2;
use filemar_ui_base::geom::{V2, v2};
use gpui::{Path, Pixels, Rgba, Window, point, px};

/// The projected point `p` as a GPUI point.
pub(crate) fn pp(p: P2) -> gpui::Point<Pixels> {
    point(px(p[0]), px(p[1]))
}

/// The projected point `p` as a window point.
pub(crate) fn v2_of(p: P2) -> V2 {
    v2(p[0], p[1])
}

/// A convex polygon as one path (a triangle fan).
pub(crate) fn fill(window: &mut Window, pts: &[P2], color: Rgba) {
    let Some((first, rest)) = pts.split_first() else { return };
    let mut path = Path::new(pp(*first));
    for &p in rest {
        path.line_to(pp(p));
    }
    window.paint_path(path, color);
}
