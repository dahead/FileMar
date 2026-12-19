//! The background behind the level, in two layers that move slower than the camera (parallax, still with reduced
//! motion). Each zone shows a [`Scenery`] of its own: the theme's family (`model::kind`) has several, deep folders
//! (caves) theirs, and the zones of a level take them in turn from where the folder's seed says, so folders of one
//! kind differ as well. Where two zones meet, their backgrounds blend over a few pixels, and each zone's background
//! wears its tint faintly (`zone_tint`). The sceneries are drawn in [`outdoor`], [`gallery`], [`stage`],
//! [`warehouse`], [`board`] and [`cave`].

mod board;
mod cave;
mod gallery;
mod outdoor;
mod stage;
mod warehouse;

use super::art::Theme;
use super::render::{Canvas, Scene};
use super::zone_tint::ZoneTint;
use crate::model::{Family, GROUND, Ground, TILE_PX, ZoneIx};
use crate::theme as tp;
use filemar_view::art::mix;

const T: f32 = TILE_PX as f32;
/// How far (tiles) a zone's background reaches into its neighbor's from their border.
const BLEND: f32 = 1.5;
/// How many bands the sky (or wall) has from the top to the ground.
const SKY_BANDS: f32 = 8.0;
/// The cell numbers told apart by `noise` (larger ones repeat).
const CELLS: i64 = 1 << 24;

/// One column of the background: where it is in the far and the near layer, the ground's line, the folder's seed,
/// the image's height.
#[derive(Clone, Copy)]
pub(super) struct Column {
    pub(super) fx: f32,
    pub(super) nx: f32,
    pub(super) ground: f32,
    pub(super) seed: f32,
    pub(super) h: f32,
}

impl Column {
    /// How far above the ground image row `y` lies (pixels; negative below it).
    pub(super) fn up(self, y: f32) -> f32 {
        self.ground - y
    }

    /// The sky's (or wall's) color at image row `y`.
    pub(super) fn sky(self, t: &Theme, y: f32) -> u32 {
        let k = ((y / self.ground.max(1.0)).clamp(0.0, 1.0) * SKY_BANDS).floor() / SKY_BANDS;
        mix(t.sky[0], t.sky[1], k)
    }
}

/// Where `x` falls in a row of cells `period` wide: the cell's number (for `noise`) and how far into it.
pub(super) fn cell(x: f32, period: f32) -> (usize, f32) {
    let n = (x / period).floor();
    ((n as i64).rem_euclid(CELLS) as usize, x - n * period)
}

/// What a zone's background shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scenery {
    /// Outdoors: rolling hills, a mountain range with snowy peaks, a pine forest, a small town's roofs.
    Hills,
    Peaks,
    Forest,
    Town,
    /// A gallery: framed pictures, tall arched windows, a hall of columns.
    Pictures,
    Windows,
    Columns,
    /// A stage: a folded curtain, a painted night with a cardboard town, a lighting rig with speakers.
    Curtain,
    NightSet,
    LightRig,
    /// A warehouse: racks of boxes, roll-up gates, a brick wall with pipes and barrels.
    Racks,
    Gates,
    Bricks,
    /// A circuit board: copper traces, resistors and capacitors, one large chip.
    Traces,
    Parts,
    Chip,
    /// A cave: a wall of rock blocks, glowing crystals, a mine's timbering with lanterns.
    Rock,
    Crystals,
    Mine,
}

impl Scenery {
    const OUTDOOR: [Scenery; 4] = [Scenery::Hills, Scenery::Peaks, Scenery::Forest, Scenery::Town];
    const GALLERY: [Scenery; 3] = [Scenery::Pictures, Scenery::Windows, Scenery::Columns];
    const STAGE: [Scenery; 3] = [Scenery::Curtain, Scenery::NightSet, Scenery::LightRig];
    const WAREHOUSE: [Scenery; 3] = [Scenery::Racks, Scenery::Gates, Scenery::Bricks];
    const FACTORY: [Scenery; 3] = [Scenery::Traces, Scenery::Parts, Scenery::Chip];
    const CAVE: [Scenery; 3] = [Scenery::Rock, Scenery::Crystals, Scenery::Mine];

    /// The sceneries of theme `t`, in the order the zones take them.
    fn of_theme(t: &Theme) -> &'static [Scenery] {
        match (t.ground, t.family) {
            (Ground::Cave, _) => &Scenery::CAVE,
            (Ground::Surface, Family::Outdoor) => &Scenery::OUTDOOR,
            (Ground::Surface, Family::Gallery) => &Scenery::GALLERY,
            (Ground::Surface, Family::Stage) => &Scenery::STAGE,
            (Ground::Surface, Family::Warehouse) => &Scenery::WAREHOUSE,
            (Ground::Surface, Family::Factory) => &Scenery::FACTORY,
        }
    }

    /// The scenery of `zone` in a folder of theme `t` whose path hashes to `seed`.
    fn of_zone(t: &Theme, zone: ZoneIx, seed: u32) -> Scenery {
        let all = Scenery::of_theme(t);
        all[(zone.place() + seed as usize) % all.len()]
    }

    /// Its color at image row `y` of column `c`.
    fn pixel(self, t: &Theme, c: Column, y: f32) -> u32 {
        match self {
            Scenery::Hills => outdoor::hills(t, c, y),
            Scenery::Peaks => outdoor::peaks(t, c, y),
            Scenery::Forest => outdoor::forest(t, c, y),
            Scenery::Town => outdoor::town(t, c, y),
            Scenery::Pictures => gallery::pictures(t, c, y),
            Scenery::Windows => gallery::windows(t, c, y),
            Scenery::Columns => gallery::columns(t, c, y),
            Scenery::Curtain => stage::curtain(t, c, y),
            Scenery::NightSet => stage::night_set(t, c, y),
            Scenery::LightRig => stage::light_rig(t, c, y),
            Scenery::Racks => warehouse::racks(t, c, y),
            Scenery::Gates => warehouse::gates(t, c, y),
            Scenery::Bricks => warehouse::bricks(t, c, y),
            Scenery::Traces => board::traces(t, c, y),
            Scenery::Parts => board::parts(t, c, y),
            Scenery::Chip => board::chip(t, c, y),
            Scenery::Rock => cave::rock(t, c, y),
            Scenery::Crystals => cave::crystals(t, c, y),
            Scenery::Mine => cave::mine(t, c, y),
        }
    }
}

/// A zone's background: its scenery in its tint.
#[derive(Clone, Copy, PartialEq, Eq)]
struct ZoneBackdrop {
    scenery: Scenery,
    tint: ZoneTint,
}

impl ZoneBackdrop {
    fn of(t: &Theme, zone: ZoneIx, seed: u32) -> ZoneBackdrop {
        ZoneBackdrop { scenery: Scenery::of_zone(t, zone, seed), tint: ZoneTint::of(zone) }
    }

    fn pixel(self, t: &Theme, c: Column, y: f32) -> u32 {
        self.tint.on_backdrop(self.scenery.pixel(t, c, y))
    }
}

pub(super) fn paint(c: &mut Canvas, s: &Scene) {
    let t = &s.theme;
    let on = if s.parallax > 0.0 { 1.0 } else { 0.0 };
    let (far_x, near_x) = (s.cam.x * tp::PARALLAX_FAR * on, s.cam.x * tp::PARALLAX_NEAR * on);
    let ground = GROUND * T - s.cam.y;
    let seed = (s.seed % 1000) as f32;
    for x in 0..c.w {
        let col = Column { fx: x as f32 + far_x, nx: x as f32 + near_x, ground, seed, h: c.h as f32 };
        let meet = s.level.zone_mix((x as f32 + s.cam.x) / T, BLEND);
        let here = ZoneBackdrop::of(t, meet.zone, s.seed);
        let other = ZoneBackdrop::of(t, meet.other, s.seed);
        let blend = meet.share > 0.0 && other != here;
        for y in 0..c.h {
            let yf = y as f32;
            let p = here.pixel(t, col, yf);
            c.px[y * c.w + x] = if blend { mix(p, other.pixel(t, col, yf), meet.share) } else { p };
        }
    }
}
