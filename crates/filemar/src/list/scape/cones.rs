//! The FSN view's light cones: a cone of light falls from high above onto every selected (or picked) object and
//! leaves a bright spot where it meets its platform, around a box's foot or on a platform's top; the cursor item
//! (the one the arrow keys go from) gets a stronger one. Only the nearest visible ones are drawn, far ones first, each
//! as two convex paths (the cone's outline and the spot).

use super::Scape;
use super::live::LIVE_BASE;
use crate::list::view_cx::ViewMut;
use crate::theme::scape::{self as sm, ScapeColors};
use filemar_core::settings::ViewMode;
use filemar_scenes::scape::{Aabb, vec3};
use filemar_scenes::scape::{P2, Projector};
use gpui::{Path, Pixels, Rgba, Window, point, px};

/// Points of a spot's rim, and of a cone's outline (the rim and the apex).
const RIM: usize = sm::CONE_SEGMENTS;

impl Scape {
    /// The light cones over the selected objects among `visible` (the frame's blocks with their distances).
    pub(super) fn paint_cones(
        &mut self,
        vcx: &mut ViewMut<'_>,
        window: &mut Window,
        pr: &Projector,
        visible: &[(u32, f32)],
        c: &ScapeColors,
    ) {
        if vcx.core.mode() != ViewMode::Fsn || (!vcx.core.has_selection() && self.picked.is_empty()) {
            return;
        }
        let current = self.current(&vcx.read());
        let mut cones = std::mem::take(&mut self.paint.cones);
        cones.clear();
        let scene = &self.stage.scene;
        cones.extend(visible.iter().copied().filter(|&(b, _)| {
            b < LIVE_BASE && (b == current || self.is_selected(&vcx.read(), scene.blocks()[b as usize].owner))
        }));
        if cones.len() > sm::MAX_CONES {
            cones.select_nth_unstable_by(sm::MAX_CONES, |a, b| a.1.total_cmp(&b.1));
            cones.truncate(sm::MAX_CONES);
        }
        cones.sort_unstable_by(|a, b| b.1.total_cmp(&a.1));
        for &(b, _) in &cones {
            let block = &scene.blocks()[b as usize];
            let (cone, spot) = if b == current { (c.cone_strong, c.spot_strong) } else { (c.cone, c.spot) };
            paint_cone(window, pr, &block.aabb, block.is_platform(), (cone, spot));
        }
        self.paint.cones = cones;
    }
}

/// One cone onto `aabb` (`platform`: onto its top, else around its foot) in the colors `(cone, spot)`.
fn paint_cone(window: &mut Window, pr: &Projector, aabb: &Aabb, platform: bool, colors: (Rgba, Rgba)) {
    let (lo, hi) = (aabb.min, aabb.max);
    let (cx, cz) = ((lo.x + hi.x) * 0.5, (lo.z + hi.z) * 0.5);
    let (floor, radius) =
        if platform { (hi.y, 0.45 * (hi.x - lo.x).min(hi.z - lo.z)) } else { (lo.y, sm::CONE_RADIUS) };
    let mut rim = [[0.0f32; 2]; RIM];
    for (k, p) in rim.iter_mut().enumerate() {
        let (sin, cos) = (k as f32 / RIM as f32 * std::f32::consts::TAU).sin_cos();
        let Some(at) = pr.point(vec3(cx + radius * cos, floor + 0.02, cz + radius * sin)) else { return };
        *p = at;
    }
    let height = sm::CONE_HEIGHT.max(radius * 3.0);
    if let Some(apex) = pr.point(vec3(cx, hi.y.max(floor) + height, cz)) {
        let mut pts = [[0.0f32; 2]; RIM + 1];
        pts[..RIM].copy_from_slice(&rim);
        pts[RIM] = apex;
        let mut hull = [[0.0f32; 2]; 2 * (RIM + 1)];
        let n = convex_hull(&mut pts, &mut hull);
        fill(window, &hull[..n], colors.0);
    }
    fill(window, &rim, colors.1);
}

/// The convex hull of `pts` (sorted in place) into `out`, counterclockwise on the screen; returns its length.
fn convex_hull(pts: &mut [P2], out: &mut [P2]) -> usize {
    pts.sort_unstable_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    let cross = |o: P2, a: P2, b: P2| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut n = 0;
    for pass in 0..2 {
        let start = n;
        let mut walk = |p: P2, n: &mut usize| {
            while *n >= start + 2 && cross(out[*n - 2], out[*n - 1], p) <= 0.0 {
                *n -= 1;
            }
            out[*n] = p;
            *n += 1;
        };
        if pass == 0 {
            pts.iter().for_each(|&p| walk(p, &mut n));
        } else {
            pts.iter().rev().for_each(|&p| walk(p, &mut n));
        }
        // The last point of each half is the first of the other.
        n -= 1;
    }
    n
}

fn pp(p: P2) -> gpui::Point<Pixels> {
    point(px(p[0]), px(p[1]))
}

/// A convex polygon as one path.
fn fill(window: &mut Window, pts: &[P2], color: Rgba) {
    let Some((first, rest)) = pts.split_first() else { return };
    let mut path = Path::new(pp(*first));
    for &p in rest {
        path.line_to(pp(p));
    }
    window.paint_path(path, color);
}
