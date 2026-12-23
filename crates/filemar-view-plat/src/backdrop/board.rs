//! The circuit board's sceneries: copper traces with pads behind chips with their pins; resistors with color bands
//! on a grid behind capacitors; one large chip with pins on all sides and its marking, traces behind it.

use super::{Column, Theme, cell};
use filemar_view::art::{mix, noise, scale};

/// A pin's metal, a resistor's body, a capacitor's sleeve.
const PIN: u32 = 0xFFB8BCC4;
const RESISTOR: u32 = 0xFFD8C090;
const SLEEVE: u32 = 0xFF2A4A9A;
/// A resistor's color bands, chosen in turn by its cell.
const BANDS: [u32; 5] = [0xFF8A2A1A, 0xFFE0402A, 0xFFE8A030, 0xFF3A8A3A, 0xFF101010];

/// The traces and pads of the board, under everything on it.
fn traces_under(t: &Theme, c: Column) -> impl Fn(f32) -> u32 {
    let xi = c.fx as i32;
    let (stretch, lane) = ((c.fx / 40.0) as usize, xi as usize / 14);
    let on_lane = xi.rem_euclid(14) == 7;
    let pad = scale(t.far, 1.25);
    move |y| {
        let yi = y as i32;
        let row = yi.rem_euclid(10) == 5 && noise(stretch, yi as usize / 10, 29) > 0.72;
        let col = on_lane && noise(lane, yi as usize / 30, 31) > 0.78;
        if row && col {
            return pad;
        }
        if row || col {
            return t.far;
        }
        scale(c.sky(y), 0.96 + noise(xi as usize / 3, yi as usize / 3, 33) * 0.08)
    }
}

pub(super) fn traces(t: &Theme, c: Column) -> impl Fn(f32) -> u32 {
    let under = traces_under(t, c);
    let (n, at) = cell(c.nx, 70.0);
    let on_chip = noise(n, 3, 25) > 0.4 && (14.0..54.0).contains(&at);
    let pin = (at as i32).rem_euclid(4) < 2;
    let (top, bottom) = (c.ground - 30.0, c.ground - 6.0);
    move |y| {
        if on_chip {
            if (top..bottom).contains(&y) {
                return scale(t.near, 0.95 + noise(at as usize, y as usize, 27) * 0.08);
            }
            if pin && ((top - 3.0..top).contains(&y) || (bottom..bottom + 3.0).contains(&y)) {
                return PIN;
            }
        }
        under(y)
    }
}

pub(super) fn parts(t: &Theme, c: Column) -> impl Fn(f32) -> u32 {
    let under = traces_under(t, c);
    let (_, at) = cell(c.nx + c.seed * 3.0, 48.0);
    let on_capacitor = (18.0..30.0).contains(&at);
    let sleeve = mix(t.near, SLEEVE, 0.6);
    let round = 0.75 + 0.4 * ((at - 18.0) / 12.0 * std::f32::consts::PI).sin();
    let stripe = (26.0..28.0).contains(&at);
    let (lid, side) = (scale(sleeve, 1.3), scale(sleeve, if stripe { 1.6 } else { round }));
    let (nx, ax) = cell(c.fx, 34.0);
    let on_body = (8.0..24.0).contains(&ax);
    let band = [11.0, 14.0, 17.0, 20.0].iter().position(|&b| (b..b + 1.5).contains(&ax));
    let on_lead = (2.0..8.0).contains(&ax) || (24.0..30.0).contains(&ax);
    let on_pad = (0.0..2.0).contains(&ax) || (30.0..32.0).contains(&ax);
    move |y| {
        let up = c.up(y);
        if on_capacitor && (0.0..34.0).contains(&up) {
            return if up > 32.0 { lid } else { side };
        }
        let (ny, ay) = cell(up, 26.0);
        if up > 0.0 && (10.0..16.0).contains(&ay) && noise(nx, ny, 93) > 0.45 {
            if on_body {
                return band.map_or(RESISTOR, |k| BANDS[(nx + ny + k) % BANDS.len()]);
            }
            if on_lead && (12.5..13.5).contains(&ay) {
                return PIN;
            }
            if on_pad && (12.0..14.0).contains(&ay) {
                return scale(t.far, 1.2);
            }
        }
        under(y)
    }
}

pub(super) fn chip(t: &Theme, c: Column) -> impl Fn(f32) -> u32 {
    let under = traces_under(t, c);
    let (_, at) = cell(c.nx + c.seed * 5.0, 240.0);
    let (x0, x1, bottom, top) = (40.0, 180.0, 26.0, 126.0);
    let inside_x = (x0..x1).contains(&at);
    let from_dot = (at - x0 - 10.0).powi(2);
    let by_mark = (70.0..150.0).contains(&at);
    let beside = (x0 - 4.0..x0).contains(&at) || (x1..x1 + 4.0).contains(&at);
    let end_pin = inside_x && at.rem_euclid(6.0) < 3.0;
    move |y| {
        let up = c.up(y);
        let inside_y = (bottom..top).contains(&up);
        if inside_x && inside_y {
            let k = if from_dot + (up - top + 10.0).powi(2) < 16.0 {
                0.6
            } else if by_mark && (60.0..80.0).contains(&up) {
                1.2 + noise(at as usize / 2, up as usize / 3, 95) * 0.15
            } else {
                0.95 + noise(at as usize, up as usize, 97) * 0.06
            };
            return scale(t.near, k);
        }
        let at_end = (bottom - 4.0..bottom).contains(&up) || (top..top + 4.0).contains(&up);
        if (beside && inside_y && up.rem_euclid(6.0) < 3.0) || (end_pin && at_end) {
            return PIN;
        }
        under(y)
    }
}
