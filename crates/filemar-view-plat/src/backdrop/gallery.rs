//! The gallery's sceneries on its wall: framed pictures (abstract blots of color) in two rows above a paneled
//! wainscot; tall arched windows with mullions and sills, the day outside; a hall of fluted columns under an
//! entablature, before a wall with a lattice wallpaper.

use super::{Column, Theme, cell};
use filemar_view::art::{mix, noise, scale};

/// The wainscot's height (pixels) and how far apart its panels' seams are.
const WAINSCOT: f32 = 26.0;
const PANEL: i32 = 32;
/// The day outside the windows, low and high.
const DAY_LOW: u32 = 0xFFE0F0FF;
const DAY_HIGH: u32 = 0xFF9ACCF0;
/// A picture's ground under its blots.
const CANVAS: u32 = 0xFF203040;

/// The wainscot along the wall's foot, if `up` is in it.
fn wainscot(t: &Theme, c: Column, up: f32) -> Option<u32> {
    if up > WAINSCOT {
        return None;
    }
    let seam = (c.nx as i32).rem_euclid(PANEL) == 0;
    Some(if up > WAINSCOT - 1.0 { scale(t.near, 1.3) } else { scale(t.near, if seam { 0.75 } else { 1.0 }) })
}

/// A row of framed pictures in cells `period` wide along `x`, from `bottom` up to about `top` over the ground.
fn picture(t: &Theme, x: f32, up: f32, period: f32, (bottom, top): (f32, f32), salt: usize) -> Option<u32> {
    let (n, at) = cell(x, period);
    let (x0, x1) = (period * 0.25, period * 0.75);
    let top = top + noise(n, salt, 13) * 12.0;
    if !(x0..x1).contains(&at) || !(bottom..top).contains(&up) {
        return None;
    }
    let border = at < x0 + 3.0 || at >= x1 - 3.0 || up < bottom + 3.0 || up >= top - 3.0;
    if border {
        return Some(scale(t.far, 0.9 + noise(at as usize, up as usize, 15) * 0.2));
    }
    let blot = noise((at as usize) / 6 + n * 7, (up.max(0.0) as usize) / 5, 17 + salt as u32);
    Some(mix(mix(t.sky[0], CANVAS, 0.4), t.far, blot))
}

pub(super) fn pictures(t: &Theme, c: Column, y: f32) -> u32 {
    let up = c.up(y);
    if let Some(p) = wainscot(t, c, up) {
        return p;
    }
    let low = picture(t, c.fx, up, 80.0, (86.0, 120.0), 1);
    let high = || picture(t, c.fx + 40.0, up, 80.0, (150.0, 180.0), 2);
    low.or_else(high).unwrap_or_else(|| c.sky(t, y))
}

pub(super) fn windows(t: &Theme, c: Column, y: f32) -> u32 {
    let up = c.up(y);
    if let Some(p) = wainscot(t, c, up) {
        return p;
    }
    let (_, at) = cell(c.fx, 110.0);
    let (x0, x1, mid, r) = (30.0, 80.0, 55.0, 25.0);
    let (bottom, spring) = (44.0, 170.0);
    let dx = at - mid;
    let in_arch = |grow: f32| up <= spring || dx * dx + (up - spring).powi(2) <= (r + grow).powi(2);
    if (x0 - 4.0..x1 + 4.0).contains(&at) && (bottom - 4.0..bottom).contains(&up) {
        return scale(t.far, 1.1);
    }
    if (x0..x1).contains(&at) && up >= bottom && in_arch(0.0) {
        let frame = at < x0 + 3.0 || at >= x1 - 3.0 || up < bottom + 3.0 || !in_arch(-3.0);
        let mullion = dx.abs() < 1.0 || (up - bottom).rem_euclid(30.0) < 1.0;
        if frame || mullion {
            return scale(t.far, if frame { 1.0 } else { 0.8 });
        }
        return mix(DAY_LOW, DAY_HIGH, ((up - bottom) / (spring + r - bottom)).clamp(0.0, 1.0));
    }
    let sun = (x0..x1).contains(&at) && (0.0..bottom - 4.0).contains(&up) && (up / (bottom - 4.0)) > 0.5;
    let wall = c.sky(t, y);
    if sun { mix(wall, DAY_LOW, 0.12) } else { wall }
}

pub(super) fn columns(t: &Theme, c: Column, y: f32) -> u32 {
    let up = c.up(y);
    let (shaft_top, beam_top) = (180.0, 204.0);
    if (shaft_top + 12.0..beam_top).contains(&up) {
        let dentil = up < shaft_top + 16.0 && (c.nx as i32).rem_euclid(6) < 3;
        return scale(t.stone, if dentil { 0.75 } else { 0.9 });
    }
    let (_, at) = cell(c.nx, 90.0);
    if up >= 0.0 {
        if (shaft_top..shaft_top + 12.0).contains(&up) && at < 28.0 {
            return scale(t.stone, if up < shaft_top + 3.0 { 0.8 } else { 1.0 });
        }
        if up < 8.0 && (1.0..27.0).contains(&at) {
            return scale(t.stone, if up > 6.0 { 1.05 } else { 0.85 });
        }
        if up < shaft_top && (4.0..24.0).contains(&at) {
            let flute = ((at - 4.0) as i32).rem_euclid(5) == 0;
            let round = 0.85 + 0.3 * ((at - 4.0) / 20.0 * std::f32::consts::PI).sin();
            return scale(t.stone, if flute { 0.78 } else { round });
        }
    }
    let wall = c.sky(t, y);
    let (d1, d2) = ((c.fx + up).rem_euclid(24.0), (c.fx - up).rem_euclid(24.0));
    if d1 < 1.0 || d2 < 1.0 {
        return scale(wall, 0.9);
    }
    if (d1 - 12.0).abs() < 1.5 && (d2 - 12.0).abs() < 1.5 {
        return mix(wall, t.far, 0.6);
    }
    wall
}
