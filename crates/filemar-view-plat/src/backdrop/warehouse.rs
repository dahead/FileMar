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

/// The stacked crates in the near layer, where a height over the ground is in one.
fn crates(t: &Theme, c: Column) -> impl Fn(f32) -> Option<u32> {
    let stack = (noise(c.nx as usize / CRATE_W as usize, 2, 19) * 3.0).floor() * CRATE_H as f32;
    let side = !(1..=CRATE_W - 2).contains(&(c.nx as i32).rem_euclid(CRATE_W));
    let frame = scale(t.near, 0.7);
    move |up| {
        if up > stack {
            return None;
        }
        if side || !(1..=CRATE_H - 2).contains(&(up as i32).rem_euclid(CRATE_H)) {
            return Some(frame);
        }
        Some(scale(t.near, 0.95 + noise(c.nx as usize, up as usize, 21) * 0.1))
    }
}

/// The concrete wall with its panels' seams.
fn concrete(c: Column, y: f32) -> u32 {
    scale(c.sky(y), if (y as i32).rem_euclid(24) == 0 { 0.92 } else { 1.0 })
}

pub(super) fn racks(t: &Theme, c: Column) -> impl Fn(f32) -> u32 {
    let crates = crates(t, c);
    let post = (c.fx as i32).rem_euclid(96) < 4;
    let slot = (c.fx / 22.0).floor() as usize;
    let boxed = mix(t.far, BOX, 0.55);
    move |y| {
        let up = c.up(y);
        if let Some(p) = crates(up) {
            return p;
        }
        if up <= 124.0 {
            let (shelf, over) = cell(up, 42.0);
            if post || over < 3.0 {
                return t.far;
            }
            if over < 21.0 && noise(slot, shelf, 23) > 0.45 {
                return boxed;
            }
        }
        concrete(c, y)
    }
}

pub(super) fn gates(t: &Theme, c: Column) -> impl Fn(f32) -> u32 {
    let crates = crates(t, c);
    let (_, at) = cell(c.fx, 150.0);
    let (x0, x1, top) = (20.0, 120.0, 120.0);
    let in_frame = (x0 - 4.0..x0).contains(&at) || (x1..x1 + 4.0).contains(&at);
    let in_gate = (x0..x1).contains(&at);
    let by_handle = (at - (x0 + x1) / 2.0).abs() < 6.0;
    let window_post = c.fx.rem_euclid(20.0) < 3.0;
    let window_frame = scale(t.far, 0.9);
    move |y| {
        let up = c.up(y);
        if let Some(p) = crates(up) {
            return p;
        }
        if in_frame && up >= 0.0 && up < top + 4.0 {
            let stripe = ((at + up) / 6.0) as i32 % 2 == 0;
            return if stripe { HAZARD } else { HAZARD_DARK };
        }
        if (in_frame || in_gate) && (top..top + 4.0).contains(&up) {
            return t.far;
        }
        if in_gate && (0.0..top).contains(&up) {
            if by_handle && (8.0..11.0).contains(&up) {
                return t.far;
            }
            let rib = (up as i32).rem_euclid(5) == 0;
            return scale(mix(c.sky(y), t.far, 0.35), if rib { 0.75 } else { 0.95 });
        }
        if (160.0..185.0).contains(&up) {
            let frame = window_post || up < 162.0 || up >= 183.0;
            return if frame { window_frame } else { mix(GLASS, c.sky(y), 0.4) };
        }
        concrete(c, y)
    }
}

pub(super) fn bricks(t: &Theme, c: Column) -> impl Fn(f32) -> u32 {
    let (_, at) = cell(c.nx + c.seed * 7.0, 64.0);
    let bx = at - 18.0;
    let paint = mix(t.near, BARREL, 0.5);
    let (hoop, barrel) = (scale(paint, 0.65), scale(paint, 0.7 + 0.5 * (1.0 - (bx / 10.0).powi(2)).sqrt()));
    let (_, pat) = cell(c.fx, 200.0);
    let in_down_pipe = (100.0..106.0).contains(&pat);
    let steel = |k: f32| scale(PIPE, 0.7 + 0.5 * (k * std::f32::consts::PI).sin());
    let down_pipe = steel((pat - 100.0) / 6.0);
    // The courses are shifted by half a brick in turn: whether the column is in a joint, and which brick it is in.
    let [even, odd] = [0.0, 7.0].map(|shift| {
        let x = c.fx + shift;
        (x.rem_euclid(14.0) < 1.0, (x / 14.0).max(0.0) as usize)
    });
    move |y| {
        let up = c.up(y);
        if bx.abs() < 10.0 && (0.0..30.0).contains(&up) {
            let band = (up - 6.0).abs() < 1.0 || (up - 24.0).abs() < 1.0 || up > 29.0;
            return if band { hoop } else { barrel };
        }
        if (150.0..158.0).contains(&up) {
            return steel((up - 150.0) / 8.0);
        }
        if in_down_pipe && (0.0..154.0).contains(&up) {
            return down_pipe;
        }
        let course = (up / 6.0).floor();
        let (joint, brick) = if course as i32 % 2 == 0 { even } else { odd };
        let wall = c.sky(y);
        if joint || up - course * 6.0 < 1.0 {
            return scale(wall, 1.1);
        }
        let k = noise(brick, course.max(0.0) as usize, 91);
        scale(mix(wall, BRICK, 0.45), 0.9 + k * 0.15)
    }
}
