//! Contact shadows in the landscape: a dark rectangle under each near block on its platform, a little larger than
//! the block and fallen back and left (the light comes from above front right), so blocks stand on their platform
//! instead of floating over it. Far blocks, drawn as two rectangles at the coarser detail level, get none. One path
//! per platform, painted right after the platform so nearer platforms still cover it.

use super::super::FileList;
use crate::theme::scape::{self as sm, ScapeColors};
use filemar_core::scape::math::vec3;
use filemar_core::scape::project::{P2, Poly, Projector};
use gpui::{Path, Pixels, Window, point, px};

/// The widest a block gets (a tall one, world units): a platform farther than this shows no block in detail.
const MAX_BLOCK_SIZE: f32 = 8.0;

fn pp(p: P2) -> gpui::Point<Pixels> {
    point(px(p[0]), px(p[1]))
}

impl FileList {
    /// The shadows of the near blocks standing on platform `platform`, whose top is at height `top`.
    pub(super) fn paint_shadows(&self, window: &mut Window, pr: &Projector, platform: u32, top: f32, c: &ScapeColors) {
        let scene = &self.views.scape.scene;
        let Some(g) = scene.group_of(platform).filter(|g| g.first == platform) else { return };
        let eye = pr.eye();
        let near = (g.bounds.center().distance(eye) - g.bounds.radius()).max(0.0);
        if g.end - g.first < 2 || pr.pixels(MAX_BLOCK_SIZE, near) < sm::DETAIL_PIXELS {
            return;
        }
        let (s, f) = (sm::SHADOW_SPREAD, sm::SHADOW_FALL);
        let y = top + 0.01;
        let mut path: Option<Path<Pixels>> = None;
        let mut poly = Poly::default();
        for b in g.first + 1..g.end {
            let aabb = &scene.blocks[b as usize].aabb;
            let dist = aabb.center().distance(eye);
            if pr.pixels(aabb.radius() * 2.0, dist) < sm::DETAIL_PIXELS || !pr.may_see(aabb) {
                continue;
            }
            let (lo, hi) = (aabb.min, aabb.max);
            let quad = [
                vec3(lo.x - s - f, y, lo.z - s - f),
                vec3(hi.x + s, y, lo.z - s - f),
                vec3(hi.x + s, y, hi.z + s),
                vec3(lo.x - s - f, y, hi.z + s),
            ];
            if !pr.polygon(&quad, &mut poly) {
                continue;
            }
            let pts = poly.points();
            let path = path.get_or_insert_with(|| Path::new(pp(pts[0])));
            let solid = (point(0.0, 1.0), point(0.0, 1.0), point(0.0, 1.0));
            for i in 1..pts.len() - 1 {
                path.push_triangle((pp(pts[0]), pp(pts[i]), pp(pts[i + 1])), solid);
            }
        }
        if let Some(path) = path {
            // Far ones fade with the fog like the blocks.
            let color = gpui::Rgba { a: c.shadow.a * (1.0 - sm::fog_amount(near)), ..c.shadow };
            window.paint_path(path, color);
        }
    }
}
