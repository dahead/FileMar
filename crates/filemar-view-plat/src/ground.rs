//! The ground and the tunnels under it drawn into the level image: the flat ground in the theme's surface tiles from
//! one end of the level to the other, under it the tunnels, each with a brick wall behind it and a floor of its own,
//! below the lowest one solid rock. Where files stand on the ground it wears their zone's tint (`zone_tint`). A
//! fanned-out stack's slots have a golden rim, on whatever they stand.

use super::art::WALL_W;
use super::render::{Canvas, Scene, fill};
use super::zone_tint::ZoneTint;
use crate::model::{GROUND, STOREY_H, Spot, TILE_PX};
use filemar_ui_base::geom::V2;
use filemar_view::art::scale;

const T: f32 = TILE_PX as f32;
/// A fanned-out stack's rim and how thick it is (pixels).
const FAN_RIM: u32 = 0xFFE8B84A;
const RIM: i32 = 2;
/// How thick the floors over a tunnel are (pixels).
const SLAB: i32 = 12;
/// How dark the rock beyond the level's ends is.
const BEYOND: f32 = 0.45;

/// What an image row shows below the ground's top.
#[derive(Clone, Copy)]
enum Layer {
    /// A floor, so many pixels under its top.
    Floor(i32),
    /// A tunnel's wall, so many pixels under the top of the floor above it.
    Wall(i32),
}

impl Layer {
    /// The layer `depth` pixels under the ground's top in a level with `tunnels` tunnels.
    fn at(depth: i32, tunnels: usize) -> Layer {
        let storey = (STOREY_H * T) as i32;
        let (above, under) = (depth / storey, depth % storey);
        if above >= tunnels as i32 {
            Layer::Floor(depth - tunnels as i32 * storey)
        } else if under < SLAB {
            Layer::Floor(under)
        } else {
            Layer::Wall(under)
        }
    }
}

/// The ground and the tunnels in view.
pub(super) fn ground(c: &mut Canvas, s: &Scene, cam: V2) {
    let (cx, cy) = (cam.x as i32, cam.y as i32);
    let top = (GROUND * T) as i32 - cy;
    let end = (s.level.width * T) as i32;
    let tile = TILE_PX as i32;
    for y in top.max(0)..c.h as i32 {
        let layer = Layer::at(y - top, s.level.tunnels);
        let (tex, row, width) = match layer {
            Layer::Floor(dy) if dy < tile => (&s.tiles.top, dy, tile),
            Layer::Floor(dy) => (&s.tiles.fill, dy % tile, tile),
            Layer::Wall(dy) => (&s.tiles.wall, dy, WALL_W as i32),
        };
        let texels = &tex.px[(row * width) as usize..][..width as usize];
        let line = &mut c.px[y as usize * c.w..][..c.w];
        for (x, p) in line.iter_mut().enumerate() {
            let wx = x as i32 + cx;
            let texel = texels[wx.rem_euclid(width) as usize];
            *p = if (0..end).contains(&wx) { texel } else { scale(s.theme.fill, BEYOND) };
        }
    }
    for p in s.level.platforms.iter().filter(|p| !p.floats()) {
        let tint = ZoneTint::of(p.zone);
        let (x0, x1) = ((p.span.x0 * T) as i32 - cx, (p.span.x1 * T) as i32 - cx);
        for y in top.max(0)..(top + SLAB).min(c.h as i32) {
            for x in x0.max(0)..x1.min(c.w as i32) {
                let under = &mut c.px[y as usize * c.w + x as usize];
                *under = tint.on_ground(*under, x + cx, y - top);
            }
        }
    }
}

/// The golden rim under the files of a fanned-out stack.
pub(super) fn fan_rim(c: &mut Canvas, s: &Scene, cam: V2) {
    for o in s.level.objects.iter().filter(|o| o.fanned) {
        let Spot { y, .. } = o.spot;
        let (x0, x1) = ((o.slot.x0 * T - cam.x) as i32, (o.slot.x1 * T - cam.x) as i32);
        let top = (y * T - cam.y).round() as i32;
        fill(c, x0, top, x1, top + RIM, |_, _| FAN_RIM);
    }
}
