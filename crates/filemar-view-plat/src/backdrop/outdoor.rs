//! The outdoor sceneries under a banded sky, with clouds by day and stars by night: rolling hills; a mountain range
//! whose tall peaks carry snow, before low foothills; a pine forest, small trees far away and tall ones near; a
//! small town, tall houses far away and gabled ones near, their windows lit at night.

use super::{Column, Theme, cell};
use filemar_view::art::{mix, noise, scale};

/// A star's color, and how rare stars are (the share of the sky's pixels that are none).
const STAR: u32 = 0xFFE8E8F0;
const STAR_RARE: f32 = 0.994;
/// Clouds: the cells they drift in (far layer pixels), the share of cells without one, their lowest and highest
/// bottom over the ground, their least and most width, how far their top bulges, their brightness against the sky.
const CLOUD_CELL: f32 = 170.0;
const CLOUD_NONE: f32 = 0.35;
const CLOUD_LOW: f32 = 140.0;
const CLOUD_SPREAD: f32 = 90.0;
const CLOUD_W: f32 = 26.0;
const CLOUD_W_SPREAD: f32 = 22.0;
const CLOUD_BULGE: f32 = 0.4;
const CLOUD_WHITE: f32 = 0.55;
/// Snow on peaks taller than this, down to this far under their tips (pixels).
const SNOW_LINE: f32 = 120.0;
const SNOW_DEPTH: f32 = 14.0;
const SNOW: u32 = 0xFFF4F8FF;
/// A lit window, and a town's roofs.
const LIT: u32 = 0xFFF0D070;
const ROOF: u32 = 0xFF8A3A2A;

/// The open sky at row `y`: stars at night, else clouds.
fn open_sky(t: &Theme, c: Column, y: f32) -> u32 {
    let sky = c.sky(t, y);
    if t.stars {
        return if noise(c.fx as usize, y as usize, 3) > STAR_RARE { STAR } else { sky };
    }
    let (n, at) = cell(c.fx + c.seed * 7.0, CLOUD_CELL);
    if noise(n, 5, 51) < CLOUD_NONE {
        return sky;
    }
    let mid = CLOUD_W + noise(n, 6, 53) * (CLOUD_CELL - 2.0 * CLOUD_W);
    let w = CLOUD_W + noise(n, 8, 57) * CLOUD_W_SPREAD;
    let bottom = CLOUD_LOW + noise(n, 7, 55) * CLOUD_SPREAD;
    let dx = (at - mid) / w;
    let (up, bumps) = (c.up(y), 3.0 * (at * 0.3).sin().abs());
    let top = bottom + w * CLOUD_BULGE * (1.0 - dx * dx) + bumps;
    if dx.abs() < 1.0 && up >= bottom && up <= top {
        let shade = if up < bottom + 2.0 { 0.92 } else { 1.0 };
        return scale(mix(sky, 0xFFFFFFFF, CLOUD_WHITE), shade);
    }
    sky
}

pub(super) fn hills(t: &Theme, c: Column, y: f32) -> u32 {
    let far = 62.0 + 24.0 * (c.fx * 0.013 + c.seed).sin() + 14.0 * (c.fx * 0.031 + c.seed * 2.0).sin();
    let near = 26.0 + 12.0 * (c.nx * 0.045 + c.seed).sin() + 7.0 * (c.nx * 0.11 + c.seed * 0.7).sin();
    let up = c.up(y);
    if up <= near {
        t.near
    } else if up <= far {
        t.far
    } else {
        open_sky(t, c, y)
    }
}

/// The mountain range's height at far layer `x`: two rows of peaks, each peak a cell's triangle.
fn range(x: f32) -> f32 {
    let row = |x: f32, period: f32, low: f32, high: f32, salt: usize| {
        let (n, at) = cell(x, period);
        let h = low + noise(n, salt, 61) * (high - low);
        h - (at - period / 2.0).abs() * h / (period * 0.55)
    };
    let jag = noise((x / 3.0).max(0.0) as usize, 0, 63) * 3.0;
    row(x, 140.0, 110.0, 210.0, 1).max(row(x + 70.0, 100.0, 70.0, 140.0, 2)) + jag
}

pub(super) fn peaks(t: &Theme, c: Column, y: f32) -> u32 {
    let up = c.up(y);
    let near = 30.0 + 10.0 * (c.nx * 0.03 + c.seed).sin() + 6.0 * (c.nx * 0.09 + c.seed * 0.5).sin();
    if up <= near {
        return t.near;
    }
    let x = c.fx + c.seed * 37.0;
    let ridge = range(x);
    if up <= ridge {
        let lit = range(x + 1.0) >= ridge;
        let rock = if lit { t.far } else { scale(t.far, 0.82) };
        let snow = ridge > SNOW_LINE && up > ridge - SNOW_DEPTH - noise(x as usize / 2, 1, 65) * 6.0;
        return if snow { mix(rock, SNOW, 0.75) } else { rock };
    }
    open_sky(t, c, y)
}

/// Whether a pine of a row of them (`period` wide cells along `x`, `low` to `high` tall) covers `up`, and how lit
/// that pixel is (the trunk darker, the shady side a little).
fn pine(x: f32, up: f32, period: f32, (low, high): (f32, f32), salt: usize) -> Option<f32> {
    let (n, at) = cell(x, period);
    let dx = at - period / 2.0;
    let h = low + noise(n, salt, 71) * (high - low);
    let foot = h * 0.15;
    if up < foot {
        return (dx.abs() < 1.5 && up >= 0.0).then_some(0.6);
    }
    if up > h {
        return None;
    }
    let k = (up - foot) / (h - foot);
    let tier = (k * 4.0).fract();
    let half = period * 0.5 * (1.0 - k) * (1.0 - 0.35 * tier);
    (dx.abs() <= half).then_some(if dx < 0.0 { 1.0 } else { 0.86 })
}

pub(super) fn forest(t: &Theme, c: Column, y: f32) -> u32 {
    let up = c.up(y);
    if let Some(lit) = pine(c.nx + c.seed * 11.0, up, 26.0, (70.0, 130.0), 1) {
        return scale(t.near, lit);
    }
    if up <= 14.0 {
        return scale(t.near, 0.85);
    }
    if let Some(lit) = pine(c.fx + c.seed * 5.0, up, 16.0, (50.0, 96.0), 2) {
        return scale(t.far, lit);
    }
    let hills = 40.0 + 14.0 * (c.fx * 0.02 + c.seed).sin();
    if up <= hills {
        return mix(t.far, c.sky(t, y), 0.45);
    }
    open_sky(t, c, y)
}

/// A window of a facade: whether `(at, up)` (pixels into the building from its left and from its foot) is one, in a
/// grid `every` pixels apart, and whether it is lit at night.
fn window(at: f32, up: f32, every: (f32, f32), n: usize) -> Option<bool> {
    let (ax, ay) = (at.rem_euclid(every.0), up.rem_euclid(every.1));
    let inside = (2.0..every.0 - 2.0).contains(&ax) && (3.0..every.1 - 3.0).contains(&ay);
    let k = (at / every.0) as usize + (up / every.1) as usize * 13;
    inside.then(|| noise(n, k, 73) > 0.45)
}

pub(super) fn town(t: &Theme, c: Column, y: f32) -> u32 {
    let up = c.up(y);
    let dark = |p: u32, lit: bool| if t.stars && lit { LIT } else { scale(p, 0.7) };
    let (n, at) = cell(c.nx + c.seed * 13.0, 44.0);
    let (w, h) = (30.0 + noise(n, 1, 75) * 10.0, 34.0 + noise(n, 2, 75) * 40.0);
    if at < w && up >= 0.0 {
        if up < h {
            let lit = window(at, up, (8.0, 12.0), n);
            return lit.map_or(t.near, |lit| dark(t.near, lit));
        }
        if up < h + (w / 2.0 - (at - w / 2.0).abs()) * 0.7 {
            return mix(t.near, ROOF, 0.5);
        }
    }
    let (n, at) = cell(c.fx + c.seed * 3.0, 30.0);
    let (w, h) = (22.0 + noise(n, 3, 77) * 8.0, 60.0 + noise(n, 4, 77) * 90.0);
    if at < w && up >= 0.0 && up < h {
        let lit = window(at, up, (6.0, 9.0), n);
        return lit.map_or(t.far, |lit| dark(t.far, lit));
    }
    open_sky(t, c, y)
}
