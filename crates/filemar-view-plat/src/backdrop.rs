//! The background behind the level, by the theme's family (`model::kind`), in two layers that move slower than the
//! camera (parallax, still with reduced motion): outdoors a banded sky (stars at night) over far and near hills; a
//! gallery's wall with framed pictures above a wainscot; a stage's folded curtain under spotlights behind the stage's
//! front; a warehouse's concrete wall with racks of boxes behind stacked crates; a circuit board with copper traces
//! behind chips. Deep folders are a cave instead: rock walls with stalactites, in the family's hues.

use super::art::Theme;
use super::render::{Canvas, Scene};
use crate::model::{Family, Ground};
use crate::model::{GROUND, TILE_PX};
use crate::theme as tp;
use filemar_view::art::{mix, noise, scale};

const T: f32 = TILE_PX as f32;

/// One column of the background: where it is in the far and the near layer, the ground's line, the folder's seed.
#[derive(Clone, Copy)]
struct Column {
    fx: f32,
    nx: f32,
    ground: f32,
    seed: f32,
}

pub(super) fn paint(c: &mut Canvas, s: &Scene) {
    let t = &s.theme;
    let on = if s.parallax > 0.0 { 1.0 } else { 0.0 };
    let (far_x, near_x) = (s.cam.0 * tp::PARALLAX_FAR * on, s.cam.0 * tp::PARALLAX_NEAR * on);
    let ground = GROUND * T - s.cam.1;
    let seed = (s.seed % 1000) as f32;
    for x in 0..c.w {
        let col = Column { fx: x as f32 + far_x, nx: x as f32 + near_x, ground, seed };
        for y in 0..c.h {
            let yf = y as f32;
            c.px[y * c.w + x] = match (t.ground, t.family) {
                (Ground::Cave, _) => cave(t, col, yf, c.h as f32),
                (Ground::Surface, Family::Outdoor) => outdoor(t, col, yf),
                (Ground::Surface, Family::Gallery) => gallery(t, col, yf),
                (Ground::Surface, Family::Stage) => stage(t, col, yf),
                (Ground::Surface, Family::Warehouse) => warehouse(t, col, yf),
                (Ground::Surface, Family::Factory) => board(t, col, yf),
            };
        }
    }
}

/// The sky's color at height `y`, in eight bands from the top to the ground.
fn sky(t: &Theme, ground: f32, y: f32) -> u32 {
    let k = ((y / ground.max(1.0)).clamp(0.0, 1.0) * 8.0).floor() / 8.0;
    mix(t.sky[0], t.sky[1], k)
}

fn outdoor(t: &Theme, c: Column, y: f32) -> u32 {
    let far = 62.0 + 24.0 * (c.fx * 0.013 + c.seed).sin() + 14.0 * (c.fx * 0.031 + c.seed * 2.0).sin();
    let near = 26.0 + 12.0 * (c.nx * 0.045 + c.seed).sin() + 7.0 * (c.nx * 0.11 + c.seed * 0.7).sin();
    if y >= c.ground - near {
        t.near
    } else if y >= c.ground - far {
        t.far
    } else if t.stars && noise(c.fx as usize, y as usize, 3) > 0.994 {
        0xFFE8E8F0
    } else {
        sky(t, c.ground, y)
    }
}

fn cave(t: &Theme, c: Column, y: f32, h: f32) -> u32 {
    let drip = (c.nx * 0.09 + c.seed).sin().abs().powi(3) * 26.0 + noise(c.nx as usize / 3, 0, 7) * 6.0;
    let rise = (c.nx * 0.07 + c.seed * 1.3).sin().abs().powi(4) * 16.0;
    let (yi, fx) = (y as usize, c.fx as usize);
    if y < 10.0 + drip || y >= c.ground - rise || y >= h {
        return scale(t.near, 0.9 + noise(c.nx as usize / 2, yi / 2, 9) * 0.2);
    }
    let block = noise(fx / 12 + (yi / 8) % 2, yi / 8, 11);
    let seam = yi % 8 == 0 || (fx + (yi / 8 % 2) * 6).is_multiple_of(12);
    if seam { scale(t.sky[0], 1.4) } else { mix(t.sky[0], t.far, 0.4 + block * 0.4) }
}

/// A wall with framed pictures (abstract blots of color) and a paneled wainscot.
fn gallery(t: &Theme, c: Column, y: f32) -> u32 {
    let wainscot = c.ground - 26.0;
    if y >= wainscot {
        let seam = (c.nx as i32).rem_euclid(32) == 0;
        return if y < wainscot + 1.0 { scale(t.near, 1.3) } else { scale(t.near, if seam { 0.75 } else { 1.0 }) };
    }
    let (slot, at) = ((c.fx / 80.0).floor(), c.fx.rem_euclid(80.0));
    let (top, bottom) = (c.ground - 120.0 - noise(slot as usize, 1, 13) * 12.0, c.ground - 86.0);
    if (20.0..60.0).contains(&at) && (top..bottom).contains(&y) {
        let border = at < 23.0 || at >= 57.0 || y < top + 3.0 || y >= bottom - 3.0;
        if border {
            return scale(t.far, 0.9 + noise(at as usize, y as usize, 15) * 0.2);
        }
        let blot = noise((at as usize) / 6 + slot as usize * 7, (y as usize) / 5, 17);
        return mix(mix(t.sky[0], 0xFF203040, 0.4), t.far, blot);
    }
    sky(t, c.ground, y)
}

/// A folded curtain with a fringed valance under spotlights, and the stage's front edge.
fn stage(t: &Theme, c: Column, y: f32) -> u32 {
    let front = c.ground - 10.0;
    if y >= front {
        return scale(t.near, if (c.nx as i32).rem_euclid(24) == 0 { 0.7 } else { 1.0 });
    }
    let valance = 16.0 + 4.0 * (c.fx * 0.12).sin().abs();
    let fold = (c.fx * 0.22 + c.seed).sin().abs().powf(0.7);
    let mut p = if y < valance - 2.0 {
        scale(t.far, 0.85)
    } else if y < valance {
        0xFFD8B040
    } else {
        scale(t.far, 0.4 + 0.6 * fold)
    };
    let beam = (c.fx.rem_euclid(160.0) - 80.0).abs();
    if beam < 6.0 + y * 0.35 && y > valance {
        p = mix(p, 0xFFFFF0C0, 0.16);
    }
    p
}

/// A concrete wall with racks of boxes on beams, and stacked crates in front.
fn warehouse(t: &Theme, c: Column, y: f32) -> u32 {
    let stack = (noise(c.nx as usize / 28, 2, 19) * 3.0).floor() * 14.0;
    if y >= c.ground - stack {
        let (cx, cy) = ((c.nx as i32).rem_euclid(28), ((c.ground - y) as i32).rem_euclid(14));
        let edge = !(1..=26).contains(&cx) || !(1..=12).contains(&cy);
        return scale(t.near, if edge { 0.7 } else { 0.95 + noise(c.nx as usize, y as usize, 21) * 0.1 });
    }
    let rack_top = c.ground - 124.0;
    let in_rack = y >= rack_top;
    let post = (c.fx as i32).rem_euclid(96) < 4;
    let above = c.ground - y;
    let beam = above.rem_euclid(42.0) < 3.0;
    if in_rack && (post || beam) {
        return t.far;
    }
    if in_rack {
        let shelf = (above / 42.0).floor() as usize;
        let cell = (c.fx / 22.0).floor() as usize;
        let on_shelf = above.rem_euclid(42.0) < 3.0 + 18.0;
        if on_shelf && noise(cell, shelf, 23) > 0.45 {
            return mix(t.far, 0xFFC09050, 0.55);
        }
    }
    let panel = if (y as i32).rem_euclid(24) == 0 { 0.92 } else { 1.0 };
    scale(sky(t, c.ground, y), panel)
}

/// A circuit board: copper traces with pads, and chips with their pins in front.
fn board(t: &Theme, c: Column, y: f32) -> u32 {
    let column = (c.nx / 70.0).floor() as usize;
    let at = c.nx.rem_euclid(70.0);
    if noise(column, 3, 25) > 0.4 && (14.0..54.0).contains(&at) {
        let (top, bottom) = (c.ground - 30.0, c.ground - 6.0);
        if (top..bottom).contains(&y) {
            return scale(t.near, 0.95 + noise(at as usize, y as usize, 27) * 0.08);
        }
        let pin = (at as i32).rem_euclid(4) < 2;
        if pin && ((top - 3.0..top).contains(&y) || (bottom..bottom + 3.0).contains(&y)) {
            return 0xFFB8BCC4;
        }
    }
    let (xi, yi) = (c.fx as i32, y as i32);
    let row = yi.rem_euclid(10) == 5 && noise((c.fx / 40.0) as usize, yi as usize / 10, 29) > 0.72;
    let col = xi.rem_euclid(14) == 7 && noise(xi as usize / 14, yi as usize / 30, 31) > 0.78;
    if row && col {
        return scale(t.far, 1.25);
    }
    if row || col {
        return t.far;
    }
    let base = sky(t, c.ground, y);
    scale(base, 0.96 + noise(xi as usize / 3, yi as usize / 3, 33) * 0.08)
}
