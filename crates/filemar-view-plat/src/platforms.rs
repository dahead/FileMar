//! The platforms in the air: a slab in the theme's surface and stone with rounded ends, in the tint of its zone. A
//! new one grows out of its middle.

use super::render::{Canvas, Scene};
use super::zone_tint::ZoneTint;
use crate::model::TILE_PX;
use filemar_ui_base::geom::V2;
use filemar_view::art::{noise, scale};

/// How thick a slab is, how much of it is surface, and how far its ends are rounded off (pixels).
const THICK: i32 = 12;
const SURFACE: i32 = 5;
const ROUND: i32 = 3;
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
    for x in x0.max(0)..x1.min(c.w as i32) {
        let end = (x - x0).min(x1 - 1 - x);
        let wx = x + cam.x as i32;
        let bottom = THICK - (ROUND - end).max(0);
        for dy in 0..bottom {
            let y = top + dy;
            if y < 0 || y >= c.h as i32 {
                continue;
            }
            let p = if end == 0 || dy == bottom - 1 {
                EDGE
            } else if dy < SURFACE {
                s.tiles.top.px[dy as usize * TILE_PX + wx.rem_euclid(TILE_PX as i32) as usize]
            } else {
                let grain = noise(wx.max(0) as usize / 2, dy as usize / 2, 83) * 0.2;
                scale(s.theme.stone, if dy > bottom - 4 { 0.6 } else { 0.85 } + grain)
            };
            c.px[y as usize * c.w + x as usize] = if p == EDGE { p } else { d.tint.on_ground(p, wx, dy) };
        }
    }
}
