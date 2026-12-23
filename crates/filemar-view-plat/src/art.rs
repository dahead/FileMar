//! The world's art, all of it made here or in `pixels`: the folder themes in five families (outdoor: meadow, snow,
//! desert, forest; a gallery, a stage, a warehouse, a circuit board in three colorings each) and how they look in the
//! deeper worlds (mushroom forest, cave) and, under the open sky, by the hour, with their sky, background silhouettes
//! (drawn in `backdrop`), the platforms' colors (drawn in `material`) and the ground's surface, its fill and the
//! tunnels' brick walls drawn by small procedures; the pipes of the way up to the parent and the way on; and the
//! character's and the search dog's frames (the subfolders' openings are drawn in `openings`, the file objects in
//! `sprites`). Built once per process, a theme's tiles when a level with it is shown; pixels are `0xAARRGGBB` (alpha
//! 0: see-through).

use super::pixels::{AIR, BLINK, BODY, CRITTER, DOG_LEAP, DOG_PASS, DOG_SIT, PACK, PASS, STAND, STRIDE};
use crate::model::{DayTime, Daylight, Family, STOREY_H, TILE_PX, ThemeId, World};
use filemar_view::art::{ACCENT_KEY, Tex, mix, noise, scale};
use std::sync::OnceLock;

/// The color a critter's body gets from its problem (replaced when drawing).
pub(super) const CRITTER_KEY: u32 = 0xFF00FF02;
/// The ways' pipes: width and height, and the height of the rim at the top (pixels).
pub(super) const WAY_W: usize = 28;
pub(super) const WAY_H: usize = 34;
const WAY_RIM: usize = 9;
/// The colors of the pipe up and of the one on.
const PIPE_UP: u32 = 0xFF3FAE4E;
const PIPE_ON: u32 = 0xFF3F86D9;
/// The tunnels' wall: how long its pattern is before it repeats, and a brick's size (pixels).
pub(super) const WALL_W: usize = 128;
const BRICK_W: usize = 16;
const BRICK_H: usize = 8;

/// The colors of the platforms: their surface and their stone.
#[derive(Clone, Copy)]
pub(super) struct SlabColors {
    pub(crate) top: u32,
    pub(crate) stone: u32,
}

/// A folder theme's colors.
#[derive(Clone, Copy)]
pub(super) struct Theme {
    /// The backdrop's family (what the background shows: hills, a gallery's walls, a stage, a warehouse, a circuit
    /// board).
    pub(crate) family: Family,
    /// Sky (or wall, backdrop, board) at the top and at the horizon.
    pub(crate) sky: [u32; 2],
    /// The far and the near background silhouettes.
    pub(crate) far: u32,
    pub(crate) near: u32,
    /// The ground's surface and its fill.
    pub(crate) top: u32,
    pub(crate) fill: u32,
    pub(crate) slab: SlabColors,
    /// How far it is night: how bright the stars and the lit windows are (0 to 1).
    pub(crate) stars: f32,
    pub(crate) world: World,
}

const fn theme(family: Family, sky: [u32; 2], back: [u32; 2], ground: [u32; 3]) -> Theme {
    let [far, near] = back;
    let [top, fill, stone] = ground;
    Theme { family, sky, far, near, top, fill, slab: SlabColors { top, stone }, stars: 0.0, world: World::Meadow }
}

use Family::{Factory, Gallery, Outdoor, Stage, Warehouse};

/// The themes of each family: sky, far and near silhouettes, ground surface, fill and stone.
/// Outdoor by day: meadow, snow, desert, forest.
const OUTDOOR: [Theme; 4] = [
    theme(Outdoor, [0xFF5EA8F0, 0xFFC8E8FF], [0xFF8AB0D8, 0xFF4FA05A], [0xFF5CC04A, 0xFF8A5A34, 0xFFB07A44]),
    theme(Outdoor, [0xFF8EC8F0, 0xFFF0F8FF], [0xFFB8D0E8, 0xFF8AA8C8], [0xFFF4F8FF, 0xFF7A8AA0, 0xFFA8C0D8]),
    theme(Outdoor, [0xFFF0A040, 0xFFFFE0A0], [0xFFE0A070, 0xFFC08048], [0xFFF0C878, 0xFFB07A44, 0xFFD8A060]),
    theme(Outdoor, [0xFF3A8A8A, 0xFFB8E0C8], [0xFF3A7060, 0xFF1E4A34], [0xFF3A8A3A, 0xFF5A4028, 0xFF7A5A34]),
];
/// Gallery: cream, velvet and slate walls with gilded frames, parquet and marble.
const GALLERY: [Theme; 3] = [
    theme(Gallery, [0xFFE8DCC0, 0xFFD8C8A8], [0xFFB89868, 0xFF7A5A3A], [0xFFA0703C, 0xFF6A4A2C, 0xFFE0DCD4]),
    theme(Gallery, [0xFF7A2A30, 0xFF5A1E24], [0xFFD8B050, 0xFF3A1A1E], [0xFF8A5A34, 0xFF4A2E1C, 0xFFD8D4CC]),
    theme(Gallery, [0xFF4A5A6A, 0xFF3A4A58], [0xFFC0C8D0, 0xFF2A323C], [0xFF6A6058, 0xFF3A342E, 0xFFC8CCD0]),
];
/// Stage: red, violet and blue curtains over dark boards.
const STAGE: [Theme; 3] = [
    theme(Stage, [0xFF0A0A14, 0xFF241A30], [0xFF8A1A24, 0xFF2A1A14], [0xFF6A4A2A, 0xFF2A1E14, 0xFF4A4A52]),
    theme(Stage, [0xFF0C0814, 0xFF2A1438], [0xFF5A2A7A, 0xFF1E1420], [0xFF5A4030, 0xFF2A1E16, 0xFF5A5866]),
    theme(Stage, [0xFF080C18, 0xFF142440], [0xFF2A4A8A, 0xFF141A24], [0xFF5A4A3A, 0xFF261E18, 0xFF505A66]),
];
/// Warehouse: concrete halls with racks and crates.
const WAREHOUSE: [Theme; 3] = [
    theme(Warehouse, [0xFF8A8C90, 0xFFB8B8B4], [0xFF5A6A7A, 0xFFA07840], [0xFF9A9A96, 0xFF5A5A58, 0xFFB0A898]),
    theme(Warehouse, [0xFF6A7078, 0xFF9098A0], [0xFF3A4A5A, 0xFF8A6A3A], [0xFF8A8C88, 0xFF4A4C4A, 0xFFA8A8A0]),
    theme(Warehouse, [0xFF907A64, 0xFFC0A888], [0xFF6A4A34, 0xFF9A7040], [0xFFA09080, 0xFF5A4C40, 0xFFB8AC98]),
];
/// Factory: green, blue and black circuit boards with copper traces and chips.
const FACTORY: [Theme; 3] = [
    theme(Factory, [0xFF0E3A24, 0xFF14502E], [0xFFC89040, 0xFF1A1A1E], [0xFF2A7A4A, 0xFF0E2A1A, 0xFF8A8C90]),
    theme(Factory, [0xFF0E2440, 0xFF163460], [0xFFD8C070, 0xFF141418], [0xFF2A5A9A, 0xFF0E1A2E, 0xFF9A9CA4]),
    theme(Factory, [0xFF101214, 0xFF1C2024], [0xFFD0A050, 0xFF2A2A30], [0xFF3A3E44, 0xFF141618, 0xFFA0A4AA]),
];

/// The themes of `family`.
fn themes(family: Family) -> &'static [Theme] {
    match family {
        Outdoor => &OUTDOOR,
        Gallery => &GALLERY,
        Stage => &STAGE,
        Warehouse => &WAREHOUSE,
        Factory => &FACTORY,
    }
}

/// The theme of a folder of `family` whose path hashes to `seed`: the hash picks the variant within the family, so
/// two folders of one kind still look apart.
pub(super) fn theme_for(family: Family, seed: u32) -> ThemeId {
    ThemeId::pick(family, seed, themes(family).len())
}

/// The mushroom forest: its mist at the top and at the horizon, its silhouettes, its ground's surface, fill and stone,
/// and how much of the folder's own theme shows in them.
const FOREST_MIST: [u32; 2] = [0xFF2C2454, 0xFFA8627E];
const FOREST_FAR: u32 = 0xFF77508F;
const FOREST_NEAR: u32 = 0xFF4A3060;
const FOREST_TOP: u32 = 0xFFC86A8A;
const FOREST_FILL: u32 = 0xFF5A344A;
const FOREST_STONE: u32 = 0xFF8A5468;
const FOREST_OWN: f32 = 0.12;
/// How much of the light the darkest cave has lost.
const DARKEST: f32 = 0.55;

/// How a time of day colors the open sky and the land before it: the sky at the top and at the horizon and how much
/// of it shows, the far and the near land and how much of it shows, how bright the stars are.
struct SkyLight {
    sky: [u32; 2],
    of_sky: f32,
    land: [u32; 2],
    of_land: f32,
    stars: f32,
}

impl SkyLight {
    const MORNING: SkyLight = SkyLight {
        sky: [0xFF6A8ED0, 0xFFFFCFA8],
        of_sky: 0.75,
        land: [0xFFC8A0B0, 0xFF6A7878],
        of_land: 0.35,
        stars: 0.0,
    };
    /// The theme's own colors.
    const DAY: SkyLight = SkyLight { sky: [0; 2], of_sky: 0.0, land: [0; 2], of_land: 0.0, stars: 0.0 };
    const EVENING: SkyLight = SkyLight {
        sky: [0xFF3A2A6A, 0xFFF09060],
        of_sky: 0.88,
        land: [0xFF6A4A8A, 0xFF4A3060],
        of_land: 0.75,
        stars: 0.0,
    };
    const NIGHT: SkyLight = SkyLight {
        sky: [0xFF0A1028, 0xFF2A3A6A],
        of_sky: 0.94,
        land: [0xFF1A2448, 0xFF141A34],
        of_land: 0.86,
        stars: 1.0,
    };

    fn of(time: DayTime) -> SkyLight {
        match time {
            DayTime::Morning => Self::MORNING,
            DayTime::Day => Self::DAY,
            DayTime::Evening => Self::EVENING,
            DayTime::Night => Self::NIGHT,
        }
    }
}

impl Theme {
    /// The colors of theme `id` in `world`, by day.
    pub(crate) fn of(id: ThemeId, world: World) -> Theme {
        let all = themes(id.family());
        let own = all[id.variant() % all.len()];
        match world {
            World::Meadow => own,
            World::MushroomForest => own.mushroom_forest(),
            World::Cave(darkness) => own.cave(world, 1.0 - DARKEST * darkness.share()),
        }
    }

    /// Whether one sees the open sky: outdoors in the first world.
    pub(crate) fn open_sky(&self) -> bool {
        self.world == World::Meadow && self.family == Outdoor
    }

    /// The colors under the open sky in the light `light`; only the scenery's change.
    pub(crate) fn lit(self, light: Daylight) -> Theme {
        if !self.open_sky() {
            return self;
        }
        let at = |time: DayTime| {
            let l = SkyLight::of(time);
            Theme {
                sky: [mix(self.sky[0], l.sky[0], l.of_sky), mix(self.sky[1], l.sky[1], l.of_sky)],
                far: mix(self.far, l.land[0], l.of_land),
                near: mix(self.near, l.land[1], l.of_land),
                stars: l.stars,
                ..self
            }
        };
        light.blend(at, |a, b, k| Theme {
            sky: [mix(a.sky[0], b.sky[0], k), mix(a.sky[1], b.sky[1], k)],
            far: mix(a.far, b.far, k),
            near: mix(a.near, b.near, k),
            stars: a.stars + (b.stars - a.stars) * k,
            ..b
        })
    }

    /// The platforms' colors in a deeper world, whose own are `world`: outdoors those, else what the folder holds.
    fn slab_in(self, world: SlabColors) -> SlabColors {
        if self.family == Outdoor { world } else { self.slab }
    }

    /// In the mushroom forest: its colors with a touch of the theme's own.
    fn mushroom_forest(self) -> Theme {
        let touch = |c: u32, own: u32| mix(c, own, FOREST_OWN);
        let top = touch(FOREST_TOP, self.top);
        Theme {
            sky: [touch(FOREST_MIST[0], self.sky[0]), touch(FOREST_MIST[1], self.sky[1])],
            far: touch(FOREST_FAR, self.far),
            near: touch(FOREST_NEAR, self.near),
            top,
            fill: touch(FOREST_FILL, self.fill),
            slab: self.slab_in(SlabColors { top, stone: FOREST_STONE }),
            world: World::MushroomForest,
            ..self
        }
    }

    /// In a cave (`world`) with `light` left (0 to 1): the same hues, deep under the ground. Only the rock gets darker
    /// with the depth, not what one stands on.
    fn cave(self, world: World, light: f32) -> Theme {
        let dark = |c: u32, k: f32| mix(c, 0xFF000000, k);
        let top = mix(self.fill, 0xFF8A8A90, 0.45);
        Theme {
            sky: [scale(0xFF08070C, light), scale(dark(self.fill, 0.7), light)],
            far: scale(dark(self.fill, 0.55), light),
            near: scale(dark(self.fill, 0.35), light),
            top,
            fill: scale(dark(self.fill, 0.3), f32::midpoint(1.0, light)),
            slab: self.slab_in(SlabColors { top, stone: mix(self.slab.stone, 0xFF707078, 0.5) }),
            world,
            ..self
        }
    }
}

/// The tiles of a theme.
pub(super) struct Tiles {
    /// The ground's top row and the ground below it.
    pub(crate) top: Tex,
    pub(crate) fill: Tex,
    /// The wall behind a tunnel, one storey high.
    pub(crate) wall: Tex,
}

/// How many patterns of their own a theme's tiles have.
const PATTERNS: u32 = 10;

/// A theme in a world with its tiles, kept while a level shows it.
pub(super) struct Look {
    id: ThemeId,
    /// Its colors by day.
    pub(crate) theme: Theme,
    pub(crate) tiles: Tiles,
}

impl Look {
    /// The look of theme `id` in `world`: `kept` where it is that one.
    pub(crate) fn fitting(kept: Option<Look>, id: ThemeId, world: World) -> Look {
        kept.filter(|look| look.id == id && look.theme.world == world).unwrap_or_else(|| {
            let theme = Theme::of(id, world);
            Look { id, tiles: tiles(&theme, id.variant() as u32 * PATTERNS), theme }
        })
    }
}

/// The character's frames.
struct Frames {
    standing: Tex,
    blinking: Tex,
    running: [Tex; 4],
    in_air: Tex,
    interacting: Tex,
}

/// The search dog's frames.
struct DogFrames {
    sitting: Tex,
    leaping: Tex,
    passing: Tex,
}

/// The size of the search dog's frames (pixels).
pub(super) const DOG_W: usize = 16;
pub(super) const DOG_H: usize = 11;

/// Which frame the search dog shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DogFrame {
    Sitting,
    /// Its legs stretched: in the air, and in every other step of a run.
    Leaping,
    /// Its legs together, in the steps between.
    Passing,
}

impl DogFrame {
    /// The frame of the run after `walked` tiles.
    pub(crate) fn running(walked: f32) -> DogFrame {
        if ((walked * 1.6) as usize).is_multiple_of(2) { DogFrame::Leaping } else { DogFrame::Passing }
    }
}

/// Which frame the character shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CharacterFrame {
    Standing,
    Blinking,
    /// One of the four frames of a stride.
    Running(u8),
    InAir,
    Interacting,
}

impl CharacterFrame {
    /// The frame of the stride after `walked` tiles.
    pub(crate) fn running(walked: f32) -> CharacterFrame {
        CharacterFrame::Running(((walked * 1.4) as usize % 4) as u8)
    }
}

pub(super) struct Art {
    frames: Frames,
    dog: DogFrames,
    pub(crate) pack: Tex,
    pub(crate) critter: Tex,
    pub(crate) way_up: Tex,
    pub(crate) way_on: Tex,
}

pub(super) fn art() -> &'static Art {
    // Made on first use; process-wide because the art is the same for every tab.
    static ART: OnceLock<Art> = OnceLock::new();
    ART.get_or_init(build)
}

impl Art {
    /// The search dog's frame `frame`.
    pub(crate) fn dog(&self, frame: DogFrame) -> &Tex {
        match frame {
            DogFrame::Sitting => &self.dog.sitting,
            DogFrame::Leaping => &self.dog.leaping,
            DogFrame::Passing => &self.dog.passing,
        }
    }

    /// The character's frame `frame`.
    pub(crate) fn frame(&self, frame: CharacterFrame) -> &Tex {
        match frame {
            CharacterFrame::Standing => &self.frames.standing,
            CharacterFrame::Blinking => &self.frames.blinking,
            CharacterFrame::Running(step) => &self.frames.running[usize::from(step) % 4],
            CharacterFrame::InAir => &self.frames.in_air,
            CharacterFrame::Interacting => &self.frames.interacting,
        }
    }
}

/// The color of a pixel art letter.
fn color(c: u8) -> u32 {
    match c {
        b'#' => 0xFF1B1E24,
        b'b' => 0xFF2FB5A8,
        b'B' => 0xFF1F7F78,
        b'l' => 0xFF8FE8DC,
        b'w' => 0xFFF6F6F0,
        b'k' => 0xFF101014,
        b'f' => 0xFF6A4A2A,
        b'm' => 0xFF7A2E2E,
        b'p' => 0xFFC8843A,
        b'P' => 0xFF8A5424,
        b'y' => 0xFFF2C230,
        b'h' => 0xFFFFFFFF,
        b'c' => CRITTER_KEY,
        b'a' => ACCENT_KEY,
        _ => 0,
    }
}

fn letters(rows: &[&str], w: usize) -> Tex {
    let mut px = Vec::with_capacity(w * rows.len());
    for row in rows {
        let bytes = row.as_bytes();
        px.extend((0..w).map(|x| bytes.get(x).map_or(0, |&c| color(c))));
    }
    Tex { px, w, h: rows.len() }
}

/// A 16 by 16 frame: the body (eyes closed with `blink`) lifted by `lift` pixels over the legs.
fn frame(blink: bool, legs: &[&str; 3], lift: usize) -> Tex {
    let mut rows: Vec<&str> = BODY.to_vec();
    if blink {
        rows[7] = BLINK[0];
        rows[8] = BLINK[1];
    }
    let mut all: Vec<&str> = rows.split_off(lift.min(rows.len()));
    // A lifted body stretches the legs' top row.
    all.extend(std::iter::repeat_n(legs[0], lift));
    all.extend(legs.iter());
    letters(&all, 16)
}

fn tex(w: usize, h: usize, f: impl Fn(usize, usize) -> u32) -> Tex {
    let mut px = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            px.push(f(x, y));
        }
    }
    Tex { px, w, h }
}

fn tiles(t: &Theme, seed: u32) -> Tiles {
    let top = tex(16, 16, |x, y| {
        // The surface: a band of its own color with a ragged lower edge and a light upper rim.
        let band = 4 + (noise(x, 0, seed) * 2.5) as usize;
        if y == 0 {
            scale(t.top, 1.25)
        } else if y < band {
            scale(t.top, 0.9 + noise(x, y, seed + 1) * 0.2)
        } else {
            scale(t.fill, 0.85 + noise(x / 2, y / 2, seed + 2) * 0.25)
        }
    });
    let fill = tex(16, 16, |x, y| {
        let stone = noise(x / 4, y / 4, seed + 3) > 0.86;
        let base = if stone { mix(t.fill, 0xFF9A9AA0, 0.35) } else { t.fill };
        scale(base, 0.8 + noise(x / 2, y / 2, seed + 4) * 0.3)
    });
    let wall = tex(WALL_W, (STOREY_H * TILE_PX as f32) as usize, |x, y| {
        let course = y / BRICK_H;
        let along = x + (course % 2) * BRICK_W / 2;
        let joint = y.is_multiple_of(BRICK_H) || along.is_multiple_of(BRICK_W);
        let brick = noise((along / BRICK_W) % (WALL_W / BRICK_W), course, seed + 5) * 0.1;
        scale(t.fill, if joint { 0.3 } else { 0.46 } + brick)
    });
    Tiles { top, fill, wall }
}

/// A pipe of color `color` standing on the floor, its wider rim at the top, lit from the left.
fn pipe(color: u32) -> Tex {
    let inset = 3;
    tex(WAY_W, WAY_H, |x, y| {
        let rim = y < WAY_RIM;
        let (x0, x1) = if rim { (0, WAY_W) } else { (inset, WAY_W - inset) };
        if !(x0..x1).contains(&x) {
            return 0;
        }
        if x == x0 || x == x1 - 1 || y == 0 || y + 1 == WAY_RIM {
            return 0xFF1B1E24;
        }
        let across = (x - x0) as f32 / (x1 - x0) as f32;
        let light = match across {
            k if k < 0.12 => 0.75,
            k if k < 0.3 => 1.35,
            k if k < 0.38 => 1.6,
            k if k < 0.62 => 1.0,
            k if k < 0.85 => 0.78,
            _ => 0.55,
        };
        scale(color, if y == 1 { light * 1.2 } else { light })
    })
}

fn build() -> Art {
    Art {
        frames: Frames {
            standing: frame(false, &STAND, 0),
            blinking: frame(true, &STAND, 0),
            running: [
                frame(false, &STRIDE, 0),
                frame(false, &PASS, 1),
                frame(false, &STAND, 0),
                frame(false, &PASS, 1),
            ],
            in_air: frame(false, &AIR, 0),
            interacting: frame(true, &STAND, 1),
        },
        dog: DogFrames {
            sitting: letters(&DOG_SIT, DOG_W),
            leaping: letters(&DOG_LEAP, DOG_W),
            passing: letters(&DOG_PASS, DOG_W),
        },
        pack: letters(&PACK, 5),
        critter: letters(&CRITTER, 16),
        way_up: pipe(PIPE_UP),
        way_on: pipe(PIPE_ON),
    }
}
