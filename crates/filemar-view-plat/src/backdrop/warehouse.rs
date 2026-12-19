//! The warehouse's sceneries: a concrete wall with racks of boxes on beams behind stacked crates; roll-up gates in
//! frames with hazard stripes under a band of high windows, crates before them; a brick wall with a pipe along it and
//! down-pipes, barrels before it.

use super::{Column, Theme, cell};
use filemar_view::art::{mix, noise, scale};

/// A box on a rack, the hazard stripes' two colors, the high windows' glass, a pipe's steel, a barrel's paint, the
/// bricks' color.
const BOX: u32 = 0xFFC09050;
const HAZARD: u32 = 0xFFE8C030;
const HAZARD_DARK: u32 = 0xFF202020;
const GLASS: u32 = 0xFFB8D0E0;
const PIPE: u32 = 0xFF9A9CA0;
const BARREL: u32 = 0xFF3A6AA0;
const BRICK: u32 = 0xFFA05A3A;
/// A crate's width and height (pixels).
const CRATE_W: i32 = 28;
const CRATE_H: i32 = 14;

/// The stacked crates in the near layer, if `up` is in one.
fn crates(t: &Theme, c: Column, up: f32) -> Option<u32> {
    let stack = (noise(c.nx as usize / CRATE_W as usize, 2, 19) * 3.0).floor() * CRATE_H as f32;
    if up > stack {
        return None;
    }
    let (cx, cy) = ((c.nx as i32).rem_euclid(CRATE_W), (up as i32).rem_euclid(CRATE_H));
    let edge = !(1..=CRATE_W - 2).contains(&cx) || !(1..=CRATE_H - 2).contains(&cy);
    Some(scale(t.near, if edge { 0.7 } else { 0.95 + noise(c.nx as usize, up as usize, 21) * 0.1 }))
}

/// The concrete wall with its panels' seams.
fn concrete(t: &Theme, c: Column, y: f32) -> u32 {
    scale(c.sky(t, y), if (y as i32).rem_euclid(24) == 0 { 0.92 } else { 1.0 })
}

pub(super) fn racks(t: &Theme, c: Column, y: f32) -> u32 {
    let up = c.up(y);
    if let Some(p) = crates(t, c, up) {
        return p;
    }
    if up <= 124.0 {
        let post = (c.fx as i32).rem_euclid(96) < 4;
        let beam = up.rem_euclid(42.0) < 3.0;
        if post || beam {
            return t.far;
        }
        let shelf = (up / 42.0).floor() as usize;
        let slot = (c.fx / 22.0).floor() as usize;
        if up.rem_euclid(42.0) < 21.0 && noise(slot, shelf, 23) > 0.45 {
            return mix(t.far, BOX, 0.55);
        }
    }
    concrete(t, c, y)
}

pub(super) fn gates(t: &Theme, c: Column, y: f32) -> u32 {
    let up = c.up(y);
    if let Some(p) = crates(t, c, up) {
        return p;
    }
    let (_, at) = cell(c.fx, 150.0);
    let (x0, x1, top) = (20.0, 120.0, 120.0);
    if up >= 0.0 && up < top + 4.0 && ((x0 - 4.0..x0).contains(&at) || (x1..x1 + 4.0).contains(&at)) {
        let stripe = ((at + up) / 6.0).floor() as i32 % 2 == 0;
        return if stripe { HAZARD } else { HAZARD_DARK };
    }
    if (x0 - 4.0..x1 + 4.0).contains(&at) && (top..top + 4.0).contains(&up) {
        return t.far;
    }
    if (x0..x1).contains(&at) && (0.0..top).contains(&up) {
        let shutter = mix(c.sky(t, y), t.far, 0.35);
        let rib = (up as i32).rem_euclid(5) == 0;
        let handle = (at - (x0 + x1) / 2.0).abs() < 6.0 && (8.0..11.0).contains(&up);
        return if handle { t.far } else { scale(shutter, if rib { 0.75 } else { 0.95 }) };
    }
    if (160.0..185.0).contains(&up) {
        let frame = up < 162.0 || up >= 183.0 || c.fx.rem_euclid(20.0) < 3.0;
        return if frame { scale(t.far, 0.9) } else { mix(GLASS, c.sky(t, y), 0.4) };
    }
    concrete(t, c, y)
}

pub(super) fn bricks(t: &Theme, c: Column, y: f32) -> u32 {
    let up = c.up(y);
    let (_, at) = cell(c.nx + c.seed * 7.0, 64.0);
    let bx = at - 18.0;
    if bx.abs() < 10.0 && (0.0..30.0).contains(&up) {
        let band = (up - 6.0).abs() < 1.0 || (up - 24.0).abs() < 1.0 || up > 29.0;
        let round = 0.7 + 0.5 * (1.0 - (bx / 10.0).powi(2)).sqrt();
        return scale(mix(t.near, BARREL, 0.5), if band { 0.65 } else { round });
    }
    let (_, pat) = cell(c.fx, 200.0);
    let along = (150.0..158.0).contains(&up);
    let down = (100.0..106.0).contains(&pat) && (0.0..154.0).contains(&up);
    if along || down {
        let k = if along { (up - 150.0) / 8.0 } else { (pat - 100.0) / 6.0 };
        return scale(PIPE, 0.7 + 0.5 * (k * std::f32::consts::PI).sin());
    }
    let course = (up / 6.0).floor() as i32;
    let shift = if course % 2 == 0 { 0.0 } else { 7.0 };
    let mortar = up.rem_euclid(6.0) < 1.0 || (c.fx + shift).rem_euclid(14.0) < 1.0;
    let brick = mix(c.sky(t, y), BRICK, 0.45);
    if mortar {
        scale(c.sky(t, y), 1.1)
    } else {
        let k = noise(((c.fx + shift) / 14.0).max(0.0) as usize, course.max(0) as usize, 91);
        scale(brick, 0.9 + k * 0.15)
    }
}
