//! What a level's platforms and lifts are made of. The platforms show what the folder holds, in every world: turf
//! outdoors (rock in the caves), marble ledges in a gallery, a truss on a stage, steel beams between crates in a
//! warehouse, circuit boards in a repository. Each has a left end, a middle and a right end; the lifts' rails and
//! cabins go with it.

use super::art::Theme;
use crate::model::{Family, World};
use filemar_view::art::{mix, noise, scale};

/// How far the lowest part of a platform reaches under its top (pixels).
pub(super) const DEEPEST: i32 = 17;

const GILT: u32 = 0xFFD8B050;
const COPPER: u32 = 0xFFD09848;
const STEEL: u32 = 0xFF9AA2AE;
const DARK_STEEL: u32 = 0xFF5C626E;
const TIMBER: u32 = 0xFF8A6238;
const HAZARD: u32 = 0xFFE0B030;
const CHIP: u32 = 0xFF22242A;
const LAMP: u32 = 0xFFFFE9A0;
const GAP: u32 = 0xFF1B1E24;

/// Turf: how thick its grass is at least, how far it hangs down at its ends and in its middle, and over how many
/// pixels from an end it gets thicker.
const GRASS: i32 = 4;
const TURF_END: i32 = 5;
const TURF_SLOPE: i32 = 7;
/// Marble: how thick the plate and the molding under it are, and from where to where a bracket stands at each end.
const PLATE: i32 = 4;
const MOLDING: i32 = 10;
const BRACKET: std::ops::Range<i32> = 4..11;
const BRACKET_LOW: i32 = 17;
/// A truss: its boards, the pitch of its struts, its lower chord, and where its lamp hangs at each end.
const BOARDS: i32 = 3;
const STRUT: i32 = 8;
const CHORD: i32 = 10;
const TRUSS_LOW: i32 = 13;
const TRUSS_LAMP: std::ops::Range<i32> = 5..10;
/// A steel beam: its flanges, the space between its rivets, and the crate at each end.
const FLANGE: i32 = 3;
const BEAM_LOW: i32 = 12;
const RIVETS: i32 = 8;
const CRATE: i32 = 12;
/// A circuit board: its thickness, how wide its gold contacts and its socket are, and the chips under it (every how
/// many pixels one, from where to where, how far down).
const BOARD_LOW: i32 = 9;
const CONTACTS: i32 = 9;
const CHIP_EVERY: i32 = 26;
const CHIP_AT: std::ops::Range<i32> = 8..19;
const CHIP_LOW: i32 = 13;
/// Rock: its least thickness, how much more it can be, and the width of its lumps.
const ROCK_LOW: i32 = 9;
const ROCK_MORE: f32 = 7.0;
const LUMP: usize = 4;

/// What platforms and lifts are made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Material {
    Turf,
    Marble,
    Truss,
    Beam,
    Board,
    Rock,
}

/// A pixel column of a platform.
#[derive(Clone, Copy)]
pub(super) struct SlabColumn {
    /// How far it is from the platform's left and from its right end (pixels, from 0).
    pub(crate) from_left: i32,
    pub(crate) from_right: i32,
    /// The level's pixel column, which its pattern hangs on.
    pub(crate) x: i32,
}

impl SlabColumn {
    /// How far it is from the nearer end.
    fn end(self) -> i32 {
        self.from_left.min(self.from_right)
    }
}

/// The colors of a lift.
#[derive(Clone, Copy)]
pub(super) struct LiftColors {
    pub(crate) rail: u32,
    /// The cabin's posts and roof.
    pub(crate) frame: u32,
    pub(crate) floor: u32,
}

impl Material {
    /// What the platforms and lifts of a level in theme `t` are made of.
    pub(super) fn of(t: &Theme) -> Material {
        match (t.family, t.world) {
            (Family::Outdoor, World::Cave(_)) => Material::Rock,
            (Family::Outdoor, World::Meadow | World::MushroomForest) => Material::Turf,
            (Family::Gallery, _) => Material::Marble,
            (Family::Stage, _) => Material::Truss,
            (Family::Warehouse, _) => Material::Beam,
            (Family::Factory, _) => Material::Board,
        }
    }

    /// The colors of a lift in theme `t`.
    pub(super) fn lift(self, t: &Theme) -> LiftColors {
        let (top, stone) = (t.slab.top, t.slab.stone);
        match self {
            Material::Turf => LiftColors { rail: TIMBER, frame: scale(TIMBER, 1.3), floor: stone },
            Material::Marble => LiftColors { rail: GILT, frame: GILT, floor: stone },
            Material::Truss => LiftColors { rail: DARK_STEEL, frame: STEEL, floor: top },
            Material::Beam => LiftColors { rail: STEEL, frame: HAZARD, floor: DARK_STEEL },
            Material::Board => LiftColors { rail: COPPER, frame: scale(top, 1.3), floor: top },
            Material::Rock => LiftColors { rail: DARK_STEEL, frame: TIMBER, floor: scale(TIMBER, 0.9) },
        }
    }

    /// How far a platform reaches under its top in column `at` (pixels, at most [`DEEPEST`]).
    pub(super) fn depth(self, at: SlabColumn) -> i32 {
        let lump = |width: usize| noise(at.x.max(0) as usize / width, 0, 91);
        match self {
            Material::Turf => TURF_END + at.end().min(TURF_SLOPE) + (lump(3) * 4.0) as i32,
            Material::Marble if BRACKET.contains(&at.end()) => BRACKET_LOW - (at.end() - BRACKET.start),
            Material::Marble => {
                if at.end() < 2 {
                    PLATE
                } else {
                    MOLDING
                }
            }
            Material::Truss => TRUSS_LOW + if TRUSS_LAMP.contains(&at.end()) { 4 } else { 0 },
            Material::Beam => BEAM_LOW,
            Material::Board if CHIP_AT.contains(&at.x.rem_euclid(CHIP_EVERY)) && at.end() > CONTACTS => CHIP_LOW,
            Material::Board => BOARD_LOW,
            Material::Rock => {
                let low = ROCK_LOW + (lump(LUMP) * ROCK_MORE) as i32;
                low.min(ROCK_LOW - 4 + 2 * at.end())
            }
        }
    }

    /// The color of a platform in theme `t` in column `at`, `dy` pixels under its top; `None`: one sees through it.
    pub(super) fn face(self, t: &Theme, at: SlabColumn, dy: i32) -> Option<u32> {
        let (top, stone) = (t.slab.top, t.slab.stone);
        let (ux, uy) = (at.x.max(0) as usize, dy as usize);
        let grain = |fine: f32| 1.0 - fine / 2.0 + noise(ux, uy, 83) * fine;
        Some(match self {
            Material::Turf => {
                let grass = GRASS + (noise(ux / 2, 1, 85) * 3.0) as i32;
                if dy == 0 {
                    scale(top, 1.3)
                } else if dy < grass {
                    scale(top, grain(0.2))
                } else {
                    let pebble = noise(ux / 3, uy / 3, 87) > 0.88;
                    scale(stone, if pebble { 1.2 } else { 0.76 + noise(ux / 2, uy / 2, 83) * 0.2 })
                }
            }
            Material::Marble => {
                // A vein runs through the plate here and there.
                let vein = noise((ux + 2 * uy) / 5, 0, 89) > 0.86;
                match dy {
                    0 => scale(stone, 1.15),
                    _ if dy < PLATE => scale(stone, if vein { 0.86 } else { grain(0.05) }),
                    PLATE => scale(stone, 0.6),
                    _ if dy == PLATE + 1 => GILT,
                    _ => scale(stone, 0.8 - 0.02 * dy as f32),
                }
            }
            Material::Truss => {
                let lamp = TRUSS_LAMP.contains(&at.end());
                // A strut leans to the right, the next one back.
                let run = at.x.rem_euclid(2 * STRUT);
                let strut = if run < STRUT { run } else { 2 * STRUT - 1 - run };
                let height = dy - BOARDS - 1;
                if dy < BOARDS {
                    scale(top, if at.x.rem_euclid(12) == 0 { 0.7 } else { 1.35 - 0.12 * dy as f32 })
                } else if dy == BOARDS {
                    DARK_STEEL
                } else if dy >= TRUSS_LOW {
                    if dy == TRUSS_LOW { CHIP } else { LAMP }
                } else if dy >= CHORD {
                    scale(STEEL, if dy == CHORD { 1.1 } else { 0.8 })
                } else if at.end() < 3 || lamp && at.end() == TRUSS_LAMP.start + 2 {
                    STEEL
                } else if (strut - height).abs() <= 1 {
                    scale(STEEL, 0.9)
                } else {
                    return None;
                }
            }
            Material::Beam => {
                if at.end() < CRATE {
                    let (a, b) = (at.end(), dy);
                    let frame = !(2..CRATE - 2).contains(&a) || !(2..BEAM_LOW - 2).contains(&b);
                    let cross = (a - b).abs() < 2;
                    let wood = scale(mix(TIMBER, stone, 0.25), grain(0.12));
                    if at.end() == CRATE - 1 { GAP } else { scale(wood, if frame || cross { 1.3 } else { 0.8 }) }
                } else if dy < FLANGE {
                    scale(stone, if dy == 0 { 1.2 } else { 0.95 })
                } else if dy >= BEAM_LOW - FLANGE {
                    scale(stone, 0.8)
                } else {
                    let rivet = at.x.rem_euclid(RIVETS) < 2 && (dy - BEAM_LOW / 2).abs() <= 1;
                    scale(stone, if rivet { 1.05 } else { 0.55 })
                }
            }
            Material::Board => {
                let trace = noise(ux / 14, 0, 93) > 0.35;
                let via = at.x.rem_euclid(14) < 2;
                if dy >= BOARD_LOW - 1 {
                    // A chip hangs under the board, its legs beside it.
                    let leg =
                        at.x.rem_euclid(CHIP_EVERY) == CHIP_AT.start || at.x.rem_euclid(CHIP_EVERY) == CHIP_AT.end - 1;
                    if leg { STEEL } else { CHIP }
                } else if at.from_left < CONTACTS {
                    if at.from_left % 3 == 2 { scale(top, 0.6) } else { scale(COPPER, 1.2) }
                } else if at.from_right < CONTACTS {
                    if dy < 2 { STEEL } else { scale(CHIP, 1.6) }
                } else if dy == 0 {
                    scale(top, 1.7)
                } else if dy == 4 && trace || via && (3..6).contains(&dy) {
                    COPPER
                } else {
                    scale(top, 1.1 * grain(0.08))
                }
            }
            Material::Rock => {
                let (row, col) = (uy / 5, (ux + uy / 5 * 5) / 9);
                let seam = uy % 5 == 4 || (ux + uy / 5 * 5).is_multiple_of(9);
                let block = 0.82 + noise(col, row, 95) * 0.25;
                match dy {
                    0 => scale(top, 1.35),
                    1 => scale(top, 1.1),
                    _ => scale(stone, if seam { 0.6 } else { block }),
                }
            }
        })
    }
}
