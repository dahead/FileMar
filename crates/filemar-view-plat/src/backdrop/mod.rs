//! The background behind the level, in two layers that move slower than the camera (parallax, still with reduced
//! motion). Each zone shows a [`Scenery`] of its own: the theme's family (`model::kind`) has several, deep folders
//! (caves) theirs, and the zones of a level take them in turn from where the folder's seed says, so folders of one
//! kind differ as well. Where two zones meet, their backgrounds blend over a few pixels, and each zone's background
//! wears its tint faintly (`zone_tint`). A scenery is drawn column by column: what a column's pixels have in common
//! (where hills end, which house stands there) is worked out once, and only what changes with the row is left for
//! each pixel, as this is by far the most of a frame's work; the columns are shared out among a few threads. The sceneries are drawn in [`outdoor`], [`gallery`], [`stage`],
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
use rayon::prelude::*;
use rayon::{ThreadPool, ThreadPoolBuilder};
use std::sync::OnceLock;

const T: f32 = TILE_PX as f32;
/// How far (tiles) a zone's background reaches into its neighbor's from their border.
const BLEND: f32 = 1.5;
/// How many bands the sky (or wall) has from the top to the ground.
const SKY_BANDS: f32 = 8.0;
/// The cell numbers told apart by `noise` (larger ones repeat).
const CELLS: i64 = 1 << 24;

/// The sky's (or wall's) colors by image row, the same in every column.
#[derive(Default)]
pub(crate) struct SkyRows(Vec<u32>);

impl SkyRows {
    /// Fits the rows to an image `h` pixels high in theme `t` with the ground's line at `ground`.
    fn fit(&mut self, t: &Theme, h: usize, ground: f32) {
        self.0.clear();
        self.0.extend((0..h).map(|y| {
            let k = ((y as f32 / ground.max(1.0)).clamp(0.0, 1.0) * SKY_BANDS).floor() / SKY_BANDS;
            mix(t.sky[0], t.sky[1], k)
        }));
    }
}

/// One column of the background: where it is in the far and the near layer, the ground's line, the folder's seed,
/// the image's height, the sky's rows.
#[derive(Clone, Copy)]
pub(super) struct Column<'a> {
    pub(super) fx: f32,
    pub(super) nx: f32,
    pub(super) ground: f32,
    pub(super) seed: f32,
    pub(super) h: f32,
    sky: &'a SkyRows,
}

impl Column<'_> {
    /// How far above the ground image row `y` lies (pixels; negative below it).
    pub(super) fn up(self, y: f32) -> f32 {
        self.ground - y
    }

    /// The sky's (or wall's) color at image row `y`.
    pub(super) fn sky(self, y: f32) -> u32 {
        self.sky.0[y as usize]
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

    /// Draws column `c` of it into `rows` in `tint`.
    fn draw(self, t: &Theme, c: Column, tint: ZoneTint, rows: &mut [u32]) {
        match self {
            Scenery::Hills => fill(rows, tint, outdoor::hills(t, c)),
            Scenery::Peaks => fill(rows, tint, outdoor::peaks(t, c)),
            Scenery::Forest => fill(rows, tint, outdoor::forest(t, c)),
            Scenery::Town => fill(rows, tint, outdoor::town(t, c)),
            Scenery::Pictures => fill(rows, tint, gallery::pictures(t, c)),
            Scenery::Windows => fill(rows, tint, gallery::windows(t, c)),
            Scenery::Columns => fill(rows, tint, gallery::columns(t, c)),
            Scenery::Curtain => fill(rows, tint, stage::curtain(t, c)),
            Scenery::NightSet => fill(rows, tint, stage::night_set(t, c)),
            Scenery::LightRig => fill(rows, tint, stage::light_rig(t, c)),
            Scenery::Racks => fill(rows, tint, warehouse::racks(t, c)),
            Scenery::Gates => fill(rows, tint, warehouse::gates(t, c)),
            Scenery::Bricks => fill(rows, tint, warehouse::bricks(t, c)),
            Scenery::Traces => fill(rows, tint, board::traces(t, c)),
            Scenery::Parts => fill(rows, tint, board::parts(t, c)),
            Scenery::Chip => fill(rows, tint, board::chip(t, c)),
            Scenery::Rock => fill(rows, tint, cave::rock(t, c)),
            Scenery::Crystals => fill(rows, tint, cave::crystals(t, c)),
            Scenery::Mine => fill(rows, tint, cave::mine(t, c)),
        }
    }
}

/// Fills `rows` with the colors `pixel` gives for each row, in `tint`.
fn fill(rows: &mut [u32], tint: ZoneTint, pixel: impl Fn(f32) -> u32) {
    for (y, p) in rows.iter_mut().enumerate() {
        *p = tint.on_backdrop(pixel(y as f32));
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

    /// Draws column `c` of it into `rows`.
    fn draw(self, t: &Theme, c: Column, rows: &mut [u32]) {
        self.scenery.draw(t, c, self.tint, rows);
    }
}

/// The most threads that draw the background at once.
const MAX_THREADS: usize = 4;
/// How many columns a thread draws in a row, and how many image rows it then puts together.
const COLUMNS_AT_ONCE: usize = 32;
const ROWS_AT_ONCE: usize = 16;

/// The threads that draw the background, a pool of its own: the window waits for the image, so it must not queue
/// behind the sorting of a large folder on rayon's shared pool (`None`: the pool could not be made).
fn pool() -> Option<&'static ThreadPool> {
    static POOL: OnceLock<Option<ThreadPool>> = OnceLock::new();
    POOL.get_or_init(|| {
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(MAX_THREADS));
        ThreadPoolBuilder::new().num_threads(threads).thread_name(|i| format!("backdrop {i}")).build().ok()
    })
    .as_ref()
}

/// What drawing the background works with, kept from frame to frame: the sky's rows, and the image column by column
/// before it is turned into rows.
#[derive(Default)]
pub(crate) struct BackdropBuffers {
    sky: SkyRows,
    columns: Vec<u32>,
}

pub(super) fn paint(c: &mut Canvas, s: &Scene, buffers: &mut BackdropBuffers) {
    buffers.sky.fit(&s.theme, c.h, GROUND * T - s.cam.y);
    buffers.columns.resize(c.w * c.h, 0);
    let mut draw = || {
        draw_columns(c.h, s, &buffers.sky, &mut buffers.columns);
        turn_into_rows(&buffers.columns, c);
    };
    match pool() {
        Some(pool) => pool.install(draw),
        None => draw(),
    }
}

/// Draws the background into `columns`, each `h` pixels high.
fn draw_columns(h: usize, s: &Scene, sky: &SkyRows, columns: &mut [u32]) {
    let (t, level, cam, folder) = (&s.theme, s.level, s.cam, s.seed);
    let on = if s.parallax > 0.0 { 1.0 } else { 0.0 };
    let (far_x, near_x) = (cam.x * tp::PARALLAX_FAR * on, cam.x * tp::PARALLAX_NEAR * on);
    let ground = GROUND * T - cam.y;
    let seed = (folder % 1000) as f32;
    columns.par_chunks_mut(h).with_min_len(COLUMNS_AT_ONCE).enumerate().for_each_init(
        || vec![0; h],
        |other_rows, (x, rows)| {
            let x = x as f32;
            let col = Column { fx: x + far_x, nx: x + near_x, ground, seed, h: h as f32, sky };
            let meet = level.zone_mix((x + cam.x) / T, BLEND);
            let here = ZoneBackdrop::of(t, meet.zone, folder);
            let other = ZoneBackdrop::of(t, meet.other, folder);
            here.draw(t, col, rows);
            if meet.share > 0.0 && other != here {
                other.draw(t, col, other_rows);
                for (p, &q) in rows.iter_mut().zip(other_rows.iter()) {
                    *p = mix(*p, q, meet.share);
                }
            }
        },
    );
}

/// Puts the image together from its `columns`, a few rows at a time so that neighboring pixels stay in the cache.
fn turn_into_rows(columns: &[u32], c: &mut Canvas) {
    let (w, h) = (c.w, c.h);
    c.px.par_chunks_mut(w * ROWS_AT_ONCE).enumerate().for_each(|(k, rows)| {
        let y0 = k * ROWS_AT_ONCE;
        for (x, column) in columns.chunks_exact(h).enumerate() {
            for (line, &p) in rows.chunks_exact_mut(w).zip(&column[y0..]) {
                line[x] = p;
            }
        }
    });
}
