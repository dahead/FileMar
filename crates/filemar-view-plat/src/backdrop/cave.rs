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
/// A crystal's least height and how much taller one can be (pixels).
const CRYSTAL_H: f32 = 14.0;
const CRYSTAL_H_SPREAD: f32 = 12.0;
/// Timber, a lantern's frame and its flame.
const TIMBER: u32 = 0xFF7A5030;
const FRAME: u32 = 0xFF303030;
const FLAME: u32 = 0xFFFFD070;

/// The stalactites from the ceiling and the rock rising from the floor, where an image row is in them.
fn edges(t: &Theme, c: Column) -> impl Fn(f32) -> Option<u32> {
    let drip = (c.nx * 0.09 + c.seed).sin().abs().powi(3) * 26.0 + noise(c.nx as usize / 3, 0, 7) * 6.0;
    let rise = (c.nx * 0.07 + c.seed * 1.3).sin().abs().powi(4) * 16.0;
    move |y| {
        (y < 10.0 + drip || y >= c.ground - rise || y >= c.h)
            .then(|| scale(t.near, 0.9 + noise(c.nx as usize / 2, y as usize / 2, 9) * 0.2))
    }
}

/// A rough wall of rock, without seams.
fn rough(t: &Theme, c: Column) -> impl Fn(f32) -> u32 {
    let (lump, grain_x) = ((c.fx / 6.0).max(0.0) as usize, c.fx.max(0.0) as usize);
    move |y| {
        let k = noise(lump, (y / 6.0).max(0.0) as usize, 101);
        let grain = noise(grain_x, y.max(0.0) as usize, 103) * 0.08;
        scale(mix(t.sky[0], t.far, 0.3 + k * 0.35), 0.96 + grain)
    }
}

pub(super) fn rock(t: &Theme, c: Column) -> impl Fn(f32) -> u32 {
    let edges = edges(t, c);
    let fx = c.fx as usize;
    let seam_color = scale(t.sky[0], 1.4);
    move |y| {
        if let Some(p) = edges(y) {
            return p;
        }
        let yi = y as usize;
        let row = yi / BLOCK_H;
        if yi.is_multiple_of(BLOCK_H) || (fx + (row % 2) * BLOCK_W / 2).is_multiple_of(BLOCK_W) {
            return seam_color;
        }
        mix(t.sky[0], t.far, 0.4 + noise(fx / BLOCK_W + row % 2, row, 11) * 0.4)
    }
}

/// One crystal of a cluster: where its middle is from the column at its foot, how it leans, its height.
struct Crystal {
    x: f32,
    lean: f32,
    h: f32,
}

pub(super) fn crystals(t: &Theme, c: Column) -> impl Fn(f32) -> u32 {
    let (edges, rough) = (edges(t, c), rough(t, c));
    let (sn, sat) = cell(c.nx + c.seed * 11.0, 37.0);
    let spike = 10.0 + noise(sn, 1, 105) * 30.0;
    let spike_color = scale(t.near, if sat < 18.0 { 1.0 } else { 0.85 });
    let (n, at) = cell(c.fx + c.seed * 5.0, 90.0);
    let glow = CRYSTAL[n % CRYSTAL.len()];
    let base = 40.0 + noise(n, 2, 107) * 120.0;
    let cluster = [(3, -8.0f32), (4, 0.0), (5, 8.0)].map(|(salt, dx)| {
        let h = CRYSTAL_H + noise(n, salt, 109) * CRYSTAL_H_SPREAD;
        Crystal { x: at - 45.0 - dx, lean: dx * 0.4, h }
    });
    move |y| {
        let up = c.up(y);
        if up >= 0.0 && up < spike && (sat - 18.0).abs() < 5.0 * (1.0 - up / spike) {
            return spike_color;
        }
        if let Some(p) = edges(y) {
            return p;
        }
        let rise = up - base;
        // Too far under or over the cluster for its glow: the bare wall.
        if !(-CRYSTAL_GLOW..CRYSTAL_H + CRYSTAL_H_SPREAD + CRYSTAL_GLOW).contains(&rise) {
            return rough(y);
        }
        let mut near = f32::MAX;
        for crystal in &cluster {
            let h = crystal.h;
            let x = crystal.x - crystal.lean * (rise / h);
            if (0.0..h).contains(&rise) && x.abs() < 4.0 * (1.0 - rise / h) {
                return scale(glow, if x < 0.0 { 1.0 } else { 0.75 });
            }
            near = near.min((x * x + (rise - h / 3.0).powi(2)).sqrt());
        }
        let wall = rough(y);
        if near < CRYSTAL_GLOW { mix(wall, glow, 0.25 * (1.0 - near / CRYSTAL_GLOW).powi(2)) } else { wall }
    }
}

pub(super) fn mine(t: &Theme, c: Column) -> impl Fn(f32) -> u32 {
    let (edges, rough) = (edges(t, c), rough(t, c));
    let wood = mix(t.near, TIMBER, 0.7);
    let (_, at) = cell(c.nx + c.seed * 3.0, 120.0);
    let on_post = at < 8.0 || (92.0..100.0).contains(&at);
    let post_grain = (at as i32).rem_euclid(3) == 0;
    let lx = at - 50.0;
    move |y| {
        if let Some(p) = edges(y) {
            return p;
        }
        let up = c.up(y);
        let post = on_post && (0.0..130.0).contains(&up);
        let beam = at < 100.0 && (120.0..130.0).contains(&up);
        if post || beam {
            let grain = if post { post_grain } else { (up as i32).rem_euclid(4) == 0 };
            return scale(wood, if grain { 0.82 } else { 1.0 });
        }
        let ly = up - 104.0;
        if lx.abs() < 1.0 && (110.0..120.0).contains(&up) {
            return FRAME;
        }
        if lx.abs() < 4.0 && ly.abs() < 6.0 {
            return if lx.abs() > 2.5 || ly.abs() > 4.5 { FRAME } else { FLAME };
        }
        let wall = rough(y);
        let d = (lx * lx + ly * ly).sqrt();
        if d < LANTERN_GLOW { mix(wall, FLAME, 0.3 * (1.0 - d / LANTERN_GLOW).powi(2)) } else { wall }
    }
}
