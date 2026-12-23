//! The ground drawn into the level image, column by column: the flat ground in the theme's surface tiles from one end
//! of the level to the other, with a golden rim over the slots of a fanned-out stack. Each zone (sort group) wears its
//! tint (`zone_tint`) on everything it holds, so zones differ without differing in height. Behind it, a terrace in
//! the theme's stone carries each row of houses as high as a file.

use super::render::{Canvas, Scene};
use super::zone_tint::ZoneTint;
use crate::model::{GROUND, TILE_PX};
use filemar_ui_base::geom::V2;
use filemar_view::art::{mix, noise, scale};

const T: f32 = TILE_PX as f32;
/// A fanned-out stack's rim and how thick it is (pixels).
const FAN_RIM: u32 = 0xFFE8B84A;
const RIM: i32 = 2;
/// Height of a stone course and length of a block (pixels).
const COURSE: i32 = 8;
const BLOCK: i32 = 16;

/// The ground in view.
pub(super) fn ground(c: &mut Canvas, s: &Scene, cam: V2) {
    let (cx, cy) = (cam.x, cam.y);
    let top = (GROUND * T - cy).round() as i32;
    for x in 0..c.w {
        let wx = x as i32 + cx as i32;
        let tx = wx as f32 / T;
        if !(0.0..s.level.width).contains(&tx) {
            continue;
        }
        let tint = ZoneTint::of(s.level.zone_at(tx));
        let fanned = s.fanned.is_some_and(|span| span.contains(tx));
        for y in top.max(0)..c.h as i32 {
            let dy = y - top;
            let p = if fanned && dy < RIM { FAN_RIM } else { surface(s, wx, dy) };
            c.px[y as usize * c.w + x] = tint.on_ground(p, wx, y + cy as i32);
        }
    }
}

/// The surface tiles `dy` pixels under the ground's top.
fn surface(s: &Scene, wx: i32, dy: i32) -> u32 {
    let tx = wx.rem_euclid(16) as usize;
    if dy < 16 { s.tiles.top.px[dy.max(0) as usize * 16 + tx] } else { s.tiles.fill.px[(dy % 16) as usize * 16 + tx] }
}

/// The terrace under each row of houses: from where the character stands up to the houses' feet, with a lighter rim.
pub(super) fn terrace(c: &mut Canvas, s: &Scene, cam: V2) {
    let (cx, cy) = (cam.x, cam.y);
    let houses = &s.level.houses;
    let mut k = 0;
    while k < houses.len() {
        let mut end = k;
        while end + 1 < houses.len()
            && houses[end + 1].base == houses[k].base
            && (houses[end + 1].x0 - houses[end].x1).abs() < 0.01
        {
            end += 1;
        }
        let (top, base) = ((houses[k].base * T - cy).round() as i32, (houses[k].spot.y * T - cy).round() as i32);
        let (x0, x1) = ((houses[k].x0 * T - cx).round() as i32, (houses[end].x1 * T - cx).round() as i32);
        let stone = mix(scale(s.theme.stone, 0.8), s.theme.near, 0.35);
        for y in top.max(0)..base.min(c.h as i32) {
            for x in x0.max(0)..x1.min(c.w as i32) {
                let (wx, dy) = (x + cx as i32, y - top);
                let p = if dy < 2 {
                    scale(stone, 1.3)
                } else if dy % COURSE == 0 || (wx + (dy / COURSE % 2) * (BLOCK / 2)).rem_euclid(BLOCK) == 0 {
                    scale(stone, 0.7)
                } else {
                    scale(stone, 0.9 + noise(wx as usize / 3, dy as usize / 3, 83) * 0.12)
                };
                c.px[y as usize * c.w + x as usize] = p;
            }
        }
        k = end + 1;
    }
}
