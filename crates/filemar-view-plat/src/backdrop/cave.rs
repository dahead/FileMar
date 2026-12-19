//! The cave's sceneries, in the hues of the theme's family, between stalactites and the rising rock of the floor: a
//! wall of rock blocks; a rough wall with glowing crystal clusters and stalagmites; a mine's timbering, posts and
//! beams with lanterns that light the rock around them.

use super::{Column, Theme, cell};
use filemar_view::art::{mix, noise, scale};

/// A block of the rock wall: width and height (pixels).
const BLOCK_W: usize = 12;
const BLOCK_H: usize = 8;
/// The crystals' glow, in turn by cluster.
const CRYSTAL: [u32; 3] = [0xFF60E0F0, 0xFFD070F0, 0xFF70F0A0];
/// How far a crystal's and a lantern's glow reaches (pixels).
const CRYSTAL_GLOW: f32 = 16.0;
const LANTERN_GLOW: f32 = 30.0;
/// Timber, a lantern's frame and its flame.
const TIMBER: u32 = 0xFF7A5030;
const FRAME: u32 = 0xFF303030;
const FLAME: u32 = 0xFFFFD070;

/// The stalactites from the ceiling and the rock rising from the floor, if row `y` is in them.
fn edges(t: &Theme, c: Column, y: f32) -> Option<u32> {
    let drip = (c.nx * 0.09 + c.seed).sin().abs().powi(3) * 26.0 + noise(c.nx as usize / 3, 0, 7) * 6.0;
    let rise = (c.nx * 0.07 + c.seed * 1.3).sin().abs().powi(4) * 16.0;
    (y < 10.0 + drip || y >= c.ground - rise || y >= c.h)
        .then(|| scale(t.near, 0.9 + noise(c.nx as usize / 2, y as usize / 2, 9) * 0.2))
}

/// A rough wall of rock, without seams.
fn rough(t: &Theme, c: Column, y: f32) -> u32 {
    let k = noise((c.fx / 6.0).max(0.0) as usize, (y / 6.0).max(0.0) as usize, 101);
    let grain = noise(c.fx.max(0.0) as usize, y.max(0.0) as usize, 103) * 0.08;
    scale(mix(t.sky[0], t.far, 0.3 + k * 0.35), 0.96 + grain)
}

pub(super) fn rock(t: &Theme, c: Column, y: f32) -> u32 {
    if let Some(p) = edges(t, c, y) {
        return p;
    }
    let (yi, fx) = (y as usize, c.fx as usize);
    let block = noise(fx / BLOCK_W + (yi / BLOCK_H) % 2, yi / BLOCK_H, 11);
    let seam = yi.is_multiple_of(BLOCK_H) || (fx + (yi / BLOCK_H % 2) * BLOCK_W / 2).is_multiple_of(BLOCK_W);
    if seam { scale(t.sky[0], 1.4) } else { mix(t.sky[0], t.far, 0.4 + block * 0.4) }
}

pub(super) fn crystals(t: &Theme, c: Column, y: f32) -> u32 {
    let up = c.up(y);
    let (sn, sat) = cell(c.nx + c.seed * 11.0, 37.0);
    let spike = 10.0 + noise(sn, 1, 105) * 30.0;
    if up >= 0.0 && up < spike && (sat - 18.0).abs() < 5.0 * (1.0 - up / spike) {
        return scale(t.near, if sat < 18.0 { 1.0 } else { 0.85 });
    }
    if let Some(p) = edges(t, c, y) {
        return p;
    }
    let (n, at) = cell(c.fx + c.seed * 5.0, 90.0);
    let glow = CRYSTAL[n % CRYSTAL.len()];
    let base = 40.0 + noise(n, 2, 107) * 120.0;
    let wall = rough(t, c, y);
    let mut near = f32::MAX;
    for (k, dx) in [-8.0f32, 0.0, 8.0].into_iter().enumerate() {
        let (h, w) = (14.0 + noise(n, 3 + k, 109) * 12.0, 4.0);
        let lean = dx * 0.4;
        let rise = up - base;
        let x = at - 45.0 - dx - lean * (rise / h);
        if (0.0..h).contains(&rise) && x.abs() < w * (1.0 - rise / h) {
            return scale(glow, if x < 0.0 { 1.0 } else { 0.75 });
        }
        near = near.min((x * x + (rise - h / 3.0).powi(2)).sqrt());
    }
    if near < CRYSTAL_GLOW { mix(wall, glow, 0.25 * (1.0 - near / CRYSTAL_GLOW).powi(2)) } else { wall }
}

pub(super) fn mine(t: &Theme, c: Column, y: f32) -> u32 {
    let up = c.up(y);
    if let Some(p) = edges(t, c, y) {
        return p;
    }
    let wood = mix(t.near, TIMBER, 0.7);
    let (_, at) = cell(c.nx + c.seed * 3.0, 120.0);
    let post = (at < 8.0 || (92.0..100.0).contains(&at)) && (0.0..130.0).contains(&up);
    let beam = at < 100.0 && (120.0..130.0).contains(&up);
    if post || beam {
        let grain = if post { (at as i32).rem_euclid(3) == 0 } else { (up as i32).rem_euclid(4) == 0 };
        return scale(wood, if grain { 0.82 } else { 1.0 });
    }
    let (lx, ly) = (at - 50.0, up - 104.0);
    if lx.abs() < 1.0 && (110.0..120.0).contains(&up) {
        return FRAME;
    }
    if lx.abs() < 4.0 && ly.abs() < 6.0 {
        return if lx.abs() > 2.5 || ly.abs() > 4.5 { FRAME } else { FLAME };
    }
    let wall = rough(t, c, y);
    let d = (lx * lx + ly * ly).sqrt();
    if d < LANTERN_GLOW { mix(wall, FLAME, 0.3 * (1.0 - d / LANTERN_GLOW).powi(2)) } else { wall }
}
