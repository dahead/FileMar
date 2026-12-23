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

/// The cloud over a column of the sky: its lower and upper edge there (pixels over the ground).
struct Cloud {
    bottom: f32,
    top: f32,
}

impl Cloud {
    /// The cloud over column `c`, if there is one.
    fn over(c: Column) -> Option<Cloud> {
        let (n, at) = cell(c.fx + c.seed * 7.0, CLOUD_CELL);
        if noise(n, 5, 51) < CLOUD_NONE {
            return None;
        }
        let mid = CLOUD_W + noise(n, 6, 53) * (CLOUD_CELL - 2.0 * CLOUD_W);
        let w = CLOUD_W + noise(n, 8, 57) * CLOUD_W_SPREAD;
        let bottom = CLOUD_LOW + noise(n, 7, 55) * CLOUD_SPREAD;
        let dx = (at - mid) / w;
        let bumps = 3.0 * (at * 0.3).sin().abs();
        (dx.abs() < 1.0).then_some(Cloud { bottom, top: bottom + w * CLOUD_BULGE * (1.0 - dx * dx) + bumps })
    }

    /// Its color `up` over the ground before `sky`, if it is there.
    fn at(&self, up: f32, sky: u32) -> Option<u32> {
        let shade = if up < self.bottom + 2.0 { 0.92 } else { 1.0 };
        (up >= self.bottom && up <= self.top).then(|| scale(mix(sky, 0xFFFFFFFF, CLOUD_WHITE), shade))
    }
}

/// The open sky: clouds, and stars as far as it is night.
fn open_sky(t: &Theme, c: Column) -> impl Fn(f32) -> u32 {
    let stars = t.stars;
    let cloud = if stars < 1.0 { Cloud::over(c) } else { None };
    move |y| {
        let sky = c.sky(y);
        if let Some(cloud) = cloud.as_ref().and_then(|cloud| cloud.at(c.up(y), sky)) {
            return mix(cloud, sky, stars);
        }
        if stars > 0.0 && noise(c.fx as usize, y as usize, 3) > STAR_RARE { mix(sky, STAR, stars) } else { sky }
    }
}

pub(super) fn hills(t: &Theme, c: Column) -> impl Fn(f32) -> u32 {
    let far = 62.0 + 24.0 * (c.fx * 0.013 + c.seed).sin() + 14.0 * (c.fx * 0.031 + c.seed * 2.0).sin();
    let near = 26.0 + 12.0 * (c.nx * 0.045 + c.seed).sin() + 7.0 * (c.nx * 0.11 + c.seed * 0.7).sin();
    let sky = open_sky(t, c);
    move |y| {
        let up = c.up(y);
        if up <= near {
            t.near
        } else if up <= far {
            t.far
        } else {
            sky(y)
        }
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

pub(super) fn peaks(t: &Theme, c: Column) -> impl Fn(f32) -> u32 {
    let near = 30.0 + 10.0 * (c.nx * 0.03 + c.seed).sin() + 6.0 * (c.nx * 0.09 + c.seed * 0.5).sin();
    let x = c.fx + c.seed * 37.0;
    let ridge = range(x);
    let lit = range(x + 1.0) >= ridge;
    let rock = if lit { t.far } else { scale(t.far, 0.82) };
    let snowy = mix(rock, SNOW, 0.75);
    let snow_depth = noise(x as usize / 2, 1, 65) * 6.0;
    let sky = open_sky(t, c);
    move |y| {
        let up = c.up(y);
        if up <= near {
            t.near
        } else if up <= ridge {
            let snow = ridge > SNOW_LINE && up > ridge - SNOW_DEPTH - snow_depth;
            if snow { snowy } else { rock }
        } else {
            sky(y)
        }
    }
}

/// How lit the pine of a row of them (`period` wide cells along `x`, `low` to `high` tall) is at a height over the
/// ground (the trunk darker, the shady side a little); `None` where it does not cover that pixel.
fn pine(x: f32, period: f32, (low, high): (f32, f32), salt: usize) -> impl Fn(f32) -> Option<f32> {
    let (n, at) = cell(x, period);
    let dx = at - period / 2.0;
    let h = low + noise(n, salt, 71) * (high - low);
    let foot = h * 0.15;
    move |up| {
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
}

pub(super) fn forest(t: &Theme, c: Column) -> impl Fn(f32) -> u32 {
    let near = pine(c.nx + c.seed * 11.0, 26.0, (70.0, 130.0), 1);
    let far = pine(c.fx + c.seed * 5.0, 16.0, (50.0, 96.0), 2);
    let undergrowth = scale(t.near, 0.85);
    let hills = 40.0 + 14.0 * (c.fx * 0.02 + c.seed).sin();
    let sky = open_sky(t, c);
    move |y| {
        let up = c.up(y);
        if let Some(lit) = near(up) {
            return scale(t.near, lit);
        }
        if up <= 14.0 {
            return undergrowth;
        }
        if let Some(lit) = far(up) {
            return scale(t.far, lit);
        }
        if up <= hills {
            return mix(t.far, c.sky(y), 0.45);
        }
        sky(y)
    }
}

/// The windows of a facade `at` pixels from its left, in a grid `every` pixels apart: at a height over its foot
/// whether the window there is lit at night, `None` where there is wall.
fn window(at: f32, every: (f32, f32), n: usize) -> impl Fn(f32) -> Option<bool> {
    let beside = !(2.0..every.0 - 2.0).contains(&at.rem_euclid(every.0));
    let column = (at / every.0) as usize;
    move |up| {
        if beside || !(3.0..every.1 - 3.0).contains(&up.rem_euclid(every.1)) {
            return None;
        }
        Some(noise(n, column + (up / every.1) as usize * 13, 73) > 0.45)
    }
}

pub(super) fn town(t: &Theme, c: Column) -> impl Fn(f32) -> u32 {
    let pane = |wall: u32| {
        let dark = scale(wall, 0.7);
        let light = mix(dark, LIT, t.stars);
        move |lit: Option<bool>| lit.map_or(wall, |lit| if lit { light } else { dark })
    };
    let (near_pane, far_pane) = (pane(t.near), pane(t.far));
    let (n, near_at) = cell(c.nx + c.seed * 13.0, 44.0);
    let (near_w, near_h) = (30.0 + noise(n, 1, 75) * 10.0, 34.0 + noise(n, 2, 75) * 40.0);
    let near_windows = window(near_at, (8.0, 12.0), n);
    let gable = (near_w / 2.0 - (near_at - near_w / 2.0).abs()) * 0.7;
    let roof = mix(t.near, ROOF, 0.5);
    let (n, far_at) = cell(c.fx + c.seed * 3.0, 30.0);
    let (far_w, far_h) = (22.0 + noise(n, 3, 77) * 8.0, 60.0 + noise(n, 4, 77) * 90.0);
    let far_windows = window(far_at, (6.0, 9.0), n);
    let sky = open_sky(t, c);
    move |y| {
        let up = c.up(y);
        if near_at < near_w && up >= 0.0 {
            if up < near_h {
                return near_pane(near_windows(up));
            }
            if up < near_h + gable {
                return roof;
            }
        }
        if far_at < far_w && up >= 0.0 && up < far_h {
            return far_pane(far_windows(up));
        }
        sky(y)
    }
}
