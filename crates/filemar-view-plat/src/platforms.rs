//! The platforms in the air: a slab of the level's [`Material`] with its two ends, in the tint of its zone. A new one
//! grows out of its middle.

use super::material::{DEEPEST, Material, SlabColumn};
use super::render::{Canvas, Scene};
use super::zone_tint::ZoneTint;
use filemar_ui_base::geom::V2;

const EDGE: u32 = 0xFF1B1E24;

/// A platform as drawn this frame (level pixels).
#[derive(Clone, Copy)]
pub(super) struct PlatformDraw {
    pub(crate) x0: f32,
    pub(crate) x1: f32,
    pub(crate) top: f32,
    pub(crate) tint: ZoneTint,
    /// How much of it has grown (0 to 1).
    pub(crate) grown: f32,
}

/// Paints platform `d` with the camera at `cam`.
pub(super) fn paint(c: &mut Canvas, s: &Scene, d: &PlatformDraw, cam: V2) {
    let (middle, half) = (f32::midpoint(d.x0, d.x1), (d.x1 - d.x0) / 2.0 * d.grown);
    let (x0, x1) = ((middle - half - cam.x).round() as i32, (middle + half - cam.x).round() as i32);
    let top = (d.top - cam.y).round() as i32;
    if top >= c.h as i32 || top + DEEPEST < 0 {
        return;
    }
    let material = Material::of(&s.theme);
    for x in x0.max(0)..x1.min(c.w as i32) {
        let at = SlabColumn { from_left: x - x0, from_right: x1 - 1 - x, x: x + cam.x as i32 };
        let depth = material.depth(at);
        for dy in (-top).max(0)..depth.min(c.h as i32 - top) {
            let outline = at.from_left == 0 || at.from_right == 0 || dy == depth - 1;
            let p = match outline {
                true => EDGE,
                false => match material.face(&s.theme, at, dy) {
                    Some(p) => d.tint.on_ground(p, at.x, dy),
                    None => continue,
                },
            };
            c.px[(top + dy) as usize * c.w + x as usize] = p;
        }
    }
}
