//! The mushroom forest's sceneries in a violet mist: a glade of giant mushrooms, small ones far away and tall ones
//! near; old trunks with glowing shelf fungi; hanging vines over a thicket of small mushrooms, with spores in the air.

use super::{Column, Theme, cell};
use filemar_view::art::{mix, noise, scale};

/// The caps' colors, in turn by mushroom, and how much of them shows against the mist near and far.
const CAPS: [u32; 3] = [0xFFD8587A, 0xFFE09048, 0xFF58A8B0];
const NEAR_CAP: f32 = 0.5;
const FAR_CAP: f32 = 0.22;
/// The dots on the caps and the spores in the air, and how rare a spore is (the share of the places without one).
const DOT: u32 = 0xFFFFE8D8;
const SPORE: u32 = 0xFFFFE0A0;
const SPORE_RARE: f32 = 0.985;
/// The shelf fungi's glow.
const SHELF: u32 = 0xFF70E0C8;
/// How far apart the trunks stand, and the rows of shelves on them (pixels).
const TRUNKS: f32 = 104.0;
const SHELVES: f32 = 34.0;

/// What a height over the ground shows of a mushroom.
#[derive(Clone, Copy)]
enum Part {
    /// The stem, so bright.
    Stem(f32),
    /// The cap, so bright.
    Cap(f32),
    Dot,
}

/// A row of mushrooms: how wide a cell of it is, how low and how high their caps begin, and its salt.
#[derive(Clone, Copy)]
struct Row {
    period: f32,
    low: f32,
    high: f32,
    salt: usize,
}

/// The column of a row of mushrooms at `x`: the mushroom's color, and the part it shows at a height over the ground.
fn mushroom(x: f32, row: Row) -> (u32, impl Fn(f32) -> Option<Part>) {
    let (n, at) = cell(x, row.period);
    let half = row.period * (0.3 + noise(n, row.salt, 111) * 0.18);
    let dx = at - row.period / 2.0;
    let foot = row.low + noise(n, row.salt, 113) * (row.high - row.low);
    let arch = (1.0 - (dx / half).powi(2)).max(0.0).sqrt();
    let (cap_top, stem) = (foot + half * 0.8 * arch, (half * 0.2).max(1.5));
    let light = if dx < 0.0 { 1.05 } else { 0.88 };
    let part = move |up: f32| {
        if dx.abs() < half && up >= foot - 2.0 * arch && up < cap_top {
            let dot = noise((dx + half) as usize / 4, (up - foot + 2.0).max(0.0) as usize / 4, n as u32) > 0.86;
            return Some(if dot && arch > 0.4 { Part::Dot } else { Part::Cap(if up < foot { 0.6 } else { light }) });
        }
        (dx.abs() < stem && (0.0..foot).contains(&up)).then_some(Part::Stem(light))
    };
    (CAPS[n % CAPS.len()], part)
}

/// The color of `part` of a mushroom with a cap in `cap`, `strong` of it against the `mist`.
fn part_color(part: Part, cap: u32, mist: u32, strong: f32) -> u32 {
    match part {
        Part::Stem(light) => scale(mix(mist, DOT, strong * 0.5), light),
        Part::Cap(light) => scale(mix(mist, cap, strong), light),
        Part::Dot => mix(mist, DOT, strong),
    }
}

/// The spores in the air of a column, where a height shows one.
fn spores(c: Column) -> impl Fn(f32) -> bool {
    let n = c.nx.max(0.0) as usize / 2;
    move |y| noise(n, y as usize / 2, 115) > SPORE_RARE
}

pub(super) fn glade(t: &Theme, c: Column) -> impl Fn(f32) -> u32 {
    let near = Row { period: 118.0, low: 70.0, high: 150.0, salt: 1 };
    let far = Row { period: 58.0, low: 60.0, high: 130.0, salt: 2 };
    let (near_cap, near_part) = mushroom(c.nx + c.seed * 11.0, near);
    let (far_cap, far_part) = mushroom(c.fx + c.seed * 5.0, far);
    let moss = 18.0 + 8.0 * (c.nx * 0.05 + c.seed).sin();
    let hill = 48.0 + 16.0 * (c.fx * 0.02 + c.seed).sin();
    let under = scale(t.near, 0.85);
    move |y| {
        let up = c.up(y);
        if up <= moss {
            return under;
        }
        if let Some(part) = near_part(up) {
            return part_color(part, near_cap, t.near, NEAR_CAP);
        }
        if let Some(part) = far_part(up) {
            return part_color(part, far_cap, t.far, FAR_CAP);
        }
        if up <= hill { mix(t.far, c.sky(y), 0.4) } else { c.sky(y) }
    }
}

pub(super) fn trunks(t: &Theme, c: Column) -> impl Fn(f32) -> u32 {
    let x = c.nx + c.seed * 7.0;
    let (n, at) = cell(x, TRUNKS);
    let half = 17.0 + noise(n, 3, 117) * 12.0;
    let dx = at - TRUNKS / 2.0;
    let bark = 0.86 + noise(x.max(0.0) as usize / 3, 0, 119) * 0.28;
    let lit = if dx < -half * 0.4 { 1.15 } else { 1.0 };
    let (_, far_at) = cell(c.fx + c.seed * 3.0, 46.0);
    let far_trunk = (far_at - 23.0).abs() < 8.0;
    let far_color = mix(t.far, t.sky[0], 0.35);
    let spores = spores(c);
    move |y| {
        let up = c.up(y);
        // The trunk gets wider towards its roots.
        let root = (1.0 - up / 40.0).max(0.0).powi(2) * 16.0;
        // Shelves grow out of its sides, on one side in one row, on the other in the next.
        let (row, rise) = cell(up, SHELVES);
        let side = if (row + n).is_multiple_of(2) { dx } else { -dx };
        let out = side - half + 4.0;
        if up > 30.0 && noise(row, n, 121) > 0.3 && (0.0..16.0).contains(&out) {
            let thick = 6.0 * (1.0 - (out / 16.0).powi(2));
            if (8.0..8.0 + thick).contains(&rise) {
                return scale(mix(t.near, SHELF, 0.6), if rise < 10.0 { 0.75 } else { 1.0 });
            }
        }
        if dx.abs() < half + root {
            return scale(t.near, bark * lit);
        }
        if up <= 14.0 {
            return scale(t.near, 0.85);
        }
        if spores(y) {
            return mix(c.sky(y), SPORE, 0.6);
        }
        if far_trunk { far_color } else { c.sky(y) }
    }
}

pub(super) fn thicket(t: &Theme, c: Column) -> impl Fn(f32) -> u32 {
    let near = Row { period: 40.0, low: 18.0, high: 58.0, salt: 4 };
    let far = Row { period: 74.0, low: 90.0, high: 170.0, salt: 5 };
    let (near_cap, near_part) = mushroom(c.nx + c.seed * 9.0, near);
    let (far_cap, far_part) = mushroom(c.fx + c.seed * 2.0, far);
    // Every few pixels a vine hangs from above, leaves at its sides.
    let (vine, vine_at) = cell(c.nx + c.seed, 17.0);
    let length = 24.0 + noise(vine, 6, 123).powi(2) * 130.0;
    let off = vine_at - 8.0;
    let leafy = scale(t.near, 1.15);
    let spores = spores(c);
    move |y| {
        let up = c.up(y);
        if let Some(part) = near_part(up) {
            return part_color(part, near_cap, t.near, NEAR_CAP);
        }
        if up <= 12.0 {
            return scale(t.near, 0.85);
        }
        if y < length && noise(vine, 7, 123) > 0.35 {
            let sway = (y * 0.06 + vine as f32).sin() * 2.0;
            let leaf = (y as i32).rem_euclid(9) < 3 && (off - sway).abs() < 3.5;
            if (off - sway).abs() < 1.0 || leaf {
                return leafy;
            }
        }
        if spores(y) {
            return mix(c.sky(y), SPORE, 0.6);
        }
        far_part(up).map_or_else(|| c.sky(y), |part| part_color(part, far_cap, t.far, FAR_CAP))
    }
}
