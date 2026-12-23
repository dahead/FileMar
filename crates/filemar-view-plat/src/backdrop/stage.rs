//! The stage's sceneries behind its front edge: a folded curtain with a fringed valance under spotlights; a painted
//! night with stars, a large moon and a cardboard town whose windows are lit; a lighting rig, a truss with lamps
//! whose colored cones fall onto the boards, and stacks of speakers.

use super::{Column, Theme, cell};
use filemar_view::art::{mix, noise, scale};

/// The stage's front edge (pixels over the ground) and how far apart its boards' seams are.
const FRONT: f32 = 10.0;
const BOARD: i32 = 24;
/// The valance's fringe, the spotlights' light, the moon, a lit window, the truss's steel, a lamp's can.
const FRINGE: u32 = 0xFFD8B040;
const SPOT: u32 = 0xFFFFF0C0;
const MOON: u32 = 0xFFF0E8C8;
const LIT: u32 = 0xFFE8C860;
const STEEL: u32 = 0xFF6A6E78;
const CAN: u32 = 0xFF2A2A30;
/// The colors of the rig's lamps besides the curtain's own, in turn.
const LAMP_GOLD: u32 = 0xFFFFD060;
const LAMP_BLUE: u32 = 0xFF60A0FF;

/// The stage's front edge, where a height over the ground is on it.
fn front(t: &Theme, c: Column) -> impl Fn(f32) -> Option<u32> {
    let boards = scale(t.near, if (c.nx as i32).rem_euclid(BOARD) == 0 { 0.7 } else { 1.0 });
    move |up| (up <= FRONT).then_some(boards)
}

/// The valance with its fringe, where an image row is in it.
fn valance(t: &Theme, c: Column) -> impl Fn(f32) -> Option<u32> {
    let edge = 16.0 + 4.0 * (c.fx * 0.12).sin().abs();
    let cloth = scale(t.far, 0.85);
    move |y| {
        if y < edge - 2.0 {
            Some(cloth)
        } else if y < edge {
            Some(FRINGE)
        } else {
            None
        }
    }
}

pub(super) fn curtain(t: &Theme, c: Column) -> impl Fn(f32) -> u32 {
    let (front, valance) = (front(t, c), valance(t, c));
    let fold = (c.fx * 0.22 + c.seed).sin().abs().powf(0.7);
    let cloth = scale(t.far, 0.4 + 0.6 * fold);
    let spot_lit = mix(cloth, SPOT, 0.16);
    let beam = (c.fx.rem_euclid(160.0) - 80.0).abs();
    move |y| {
        let edge = front(c.up(y)).or_else(|| valance(y));
        edge.unwrap_or(if beam < 6.0 + y * 0.35 { spot_lit } else { cloth })
    }
}

pub(super) fn night_set(t: &Theme, c: Column) -> impl Fn(f32) -> u32 {
    let (front, valance) = (front(t, c), valance(t, c));
    let (n, house_at) = cell(c.nx + c.seed * 9.0, 34.0);
    let (w, h) = (24.0 + noise(n, 1, 81) * 8.0, 30.0 + noise(n, 2, 81) * 50.0);
    let house = scale(t.near, 0.8);
    let (pane, window) = (house_at.rem_euclid(7.0) > 2.0, (house_at / 7.0) as usize);
    let (_, at) = cell(c.fx + c.seed * 3.0, 360.0);
    let dx = at - 180.0;
    let horizon = mix(t.sky[1], t.far, 0.3);
    move |y| {
        let up = c.up(y);
        if let Some(p) = front(up).or_else(|| valance(y)) {
            return p;
        }
        if house_at < w && up < h {
            let lit = pane
                && up > FRONT + 4.0
                && up.rem_euclid(10.0) > 4.0
                && noise(n, window + (up / 10.0) as usize * 11, 83) > 0.55;
            return if lit { LIT } else { house };
        }
        let dy = up - 150.0;
        let d = (dx * dx + dy * dy).sqrt();
        if d < 22.0 {
            let crater = noise((at / 4.0) as usize, (up.max(0.0) / 4.0) as usize, 85) > 0.75;
            return scale(MOON, if crater { 0.88 } else { 1.0 });
        }
        let painted = mix(t.sky[0], horizon, (1.0 - up / c.ground.max(1.0)).clamp(0.0, 1.0));
        if d < 30.0 {
            return mix(painted, MOON, 0.12 * (30.0 - d) / 8.0);
        }
        if noise(c.fx as usize, y as usize, 87) > 0.992 { mix(painted, MOON, 0.7) } else { painted }
    }
}

pub(super) fn light_rig(t: &Theme, c: Column) -> impl Fn(f32) -> u32 {
    let front = front(t, c);
    let (top, bottom) = (14.0, 24.0);
    let (_, speaker_at) = cell(c.nx + c.seed * 5.0, 220.0);
    let bx = speaker_at - 25.0;
    let (n, at) = cell(c.fx, 52.0);
    let dx = at - 26.0;
    let lamp = [t.far, LAMP_GOLD, LAMP_BLUE][n % 3];
    move |y| {
        let up = c.up(y);
        if let Some(p) = front(up) {
            return p;
        }
        if (top..=bottom).contains(&y) {
            let rail = y < top + 2.0 || y > bottom - 2.0;
            let (d1, d2) = ((c.fx + (y - top)).rem_euclid(10.0), (c.fx - (y - top)).rem_euclid(10.0));
            if rail || d1 < 1.0 || d2 < 1.0 {
                return STEEL;
            }
        }
        if (10.0..40.0).contains(&speaker_at) && up < 60.0 {
            let row = up.rem_euclid(30.0);
            let by = row - 15.0;
            let cone = (bx * bx + by * by).sqrt();
            return scale(
                t.near,
                if row < 1.0 {
                    0.6
                } else if cone < 9.0 && cone > 6.0 {
                    1.4
                } else {
                    0.85
                },
            );
        }
        if (bottom..bottom + 9.0).contains(&y) && dx.abs() < 3.0 {
            return CAN;
        }
        let back = c.sky(y);
        let spread = 3.0 + (y - bottom - 9.0) * 0.28;
        if y > bottom + 9.0 && dx.abs() < spread {
            let fade = 0.22 * (1.0 - dx.abs() / spread).sqrt();
            return mix(back, lamp, fade);
        }
        back
    }
}
