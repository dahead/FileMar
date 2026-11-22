//! The world's art, all of it made here or in `pixels`: six folder themes (meadow, dusk, snow, desert, forest,
//! night), each with a cave variant for deep folders, with their sky, background silhouettes and ground, ledge and
//! fill tiles drawn by small procedures; the arched doors (a wooden folder door, a barred gate, a violet portal for
//! links and an orange one for links that lead back up, the way up to the parent and the way on); and the
//! character's frames. The file objects are the first-person view's 16-pixel sprites of the file classes, so a kind
//! of file looks the same in both. Built once per process; pixels are `0xAARRGGBB` (alpha 0: see-through).

use super::super::fps::art::{ACCENT_KEY, Tex, mix, noise, scale};
use super::pixels::{AIR, BLINK, BODY, CRITTER, LOCK, PACK, PASS, STAND, STRIDE};
use std::sync::OnceLock;

/// The color a critter's body gets from its problem (replaced when drawing).
pub const CRITTER_KEY: u32 = 0xFF00FF02;
/// Door textures: width and height (pixels), and the arch's radius.
pub const DOOR_W: usize = 32;
pub const DOOR_H: usize = 40;
const ARCH: f32 = 16.0;

/// A folder theme's colors.
#[derive(Clone, Copy)]
pub struct Theme {
    /// Sky at the top and at the horizon.
    pub sky: [u32; 2],
    /// The far and the near background silhouettes.
    pub far: u32,
    pub near: u32,
    /// The ground's surface, its fill and the ledges.
    pub top: u32,
    pub fill: u32,
    pub ledge: u32,
    pub stars: bool,
    /// Underground: rock walls instead of the sky, stalactites instead of hills.
    pub cave: bool,
}

const fn theme(sky: [u32; 2], far: u32, near: u32, top: u32, fill: u32, ledge: u32, stars: bool) -> Theme {
    Theme { sky, far, near, top, fill, ledge, stars, cave: false }
}

pub const THEMES: [Theme; 6] = [
    // Meadow.
    theme([0xFF5EA8F0, 0xFFC8E8FF], 0xFF8AB0D8, 0xFF4FA05A, 0xFF5CC04A, 0xFF8A5A34, 0xFFB07A44, false),
    // Dusk.
    theme([0xFF3A2A6A, 0xFFF09060], 0xFF6A4A8A, 0xFF4A3060, 0xFFC86A4A, 0xFF6A3A34, 0xFFA05A4A, false),
    // Snow.
    theme([0xFF8EC8F0, 0xFFF0F8FF], 0xFFB8D0E8, 0xFF8AA8C8, 0xFFF4F8FF, 0xFF7A8AA0, 0xFFA8C0D8, false),
    // Desert.
    theme([0xFFF0A040, 0xFFFFE0A0], 0xFFE0A070, 0xFFC08048, 0xFFF0C878, 0xFFB07A44, 0xFFD8A060, false),
    // Forest.
    theme([0xFF3A8A8A, 0xFFB8E0C8], 0xFF3A7060, 0xFF1E4A34, 0xFF3A8A3A, 0xFF5A4028, 0xFF7A5A34, false),
    // Night.
    theme([0xFF0A1028, 0xFF2A3A6A], 0xFF1A2448, 0xFF141A34, 0xFF5A6A8A, 0xFF2A3044, 0xFF6A7890, true),
];

impl Theme {
    /// The cave variant: the same hues, deep under the ground.
    pub fn cave(self) -> Theme {
        let dark = |c: u32, k: f32| mix(c, 0xFF000000, k);
        Theme {
            sky: [0xFF08070C, dark(self.fill, 0.7)],
            far: dark(self.fill, 0.55),
            near: dark(self.fill, 0.35),
            top: mix(self.fill, 0xFF8A8A90, 0.45),
            fill: dark(self.fill, 0.3),
            ledge: mix(self.ledge, 0xFF707078, 0.5),
            stars: false,
            cave: true,
        }
    }
}

/// The tiles of a theme.
pub struct Tiles {
    /// The ground's top row, the ground below it, a ledge (16 by 8).
    pub top: Tex,
    pub fill: Tex,
    pub ledge: Tex,
}

pub struct Art {
    /// By theme, on the surface and as caves.
    pub tiles: [Tiles; 6],
    pub caves: [Tiles; 6],
    /// Standing, blinking, four running frames, in the air, interacting.
    pub frames: [Tex; 8],
    pub pack: Tex,
    pub critter: Tex,
    pub lock: Tex,
    pub door: Tex,
    pub gate: Tex,
    pub portal: Tex,
    pub loop_portal: Tex,
    pub way_up: Tex,
    pub way_on: Tex,
}

pub fn art() -> &'static Art {
    static ART: OnceLock<Art> = OnceLock::new();
    ART.get_or_init(build)
}

/// The character's frames by name.
pub const STANDING: usize = 0;
pub const BLINKING: usize = 1;
pub const RUNNING: usize = 2;
pub const IN_AIR: usize = 6;
pub const INTERACTING: usize = 7;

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
    let ledge = tex(16, 8, |x, y| {
        if y == 0 {
            return scale(t.ledge, 1.3);
        }
        if y == 7 || x % 8 == 0 {
            return scale(t.ledge, 0.55);
        }
        scale(t.ledge, 0.85 + noise(x, y, seed + 5) * 0.25)
    });
    Tiles { top, fill, ledge }
}

/// An arched door texture: `inside(x, y)` paints the opening, `frame` its border (outside the arch: see-through).
fn arched(frame: u32, inside: impl Fn(usize, usize) -> u32) -> Tex {
    tex(DOOR_W, DOOR_H, |x, y| {
        let (cx, cy) = (DOOR_W as f32 / 2.0 - 0.5, ARCH);
        let d = if (y as f32) < cy { ((x as f32 - cx).powi(2) + (cy - y as f32).powi(2)).sqrt() } else { 0.0 };
        if d > ARCH {
            return 0;
        }
        let edge = d > ARCH - 2.5 || !(2..DOOR_W - 2).contains(&x);
        if edge { scale(frame, 0.85 + noise(x / 2, y / 2, 31) * 0.3) } else { inside(x, y) }
    })
}

/// A swirl between `dark` and `light` around the opening's middle.
fn swirl(dark: u32, light: u32) -> impl Fn(usize, usize) -> u32 {
    move |x, y| {
        let (dx, dy) = (x as f32 - 15.5, y as f32 - 22.0);
        let (r, a) = ((dx * dx + dy * dy).sqrt(), dy.atan2(dx));
        let s = ((r * 0.6 + a * 2.0).sin() * 0.5 + 0.5) * (1.0 - (r / 22.0).min(1.0));
        mix(dark, light, s)
    }
}

fn build() -> Art {
    let door = arched(0xFF5A5048, |x, y| {
        let (dx, dy) = (x as f32 - 15.5, y as f32 - 13.0);
        if dx * dx + dy * dy <= 9.0 {
            return 0xFFBFE6FF; // window
        }
        if (23..=24).contains(&x) && (25..=26).contains(&y) {
            return 0xFFD8C060; // knob
        }
        let gap = if (x + 1) % 6 == 0 { 0.6 } else { 1.0 };
        scale(0xFF8A5A2E, gap * (0.88 + noise(x, y / 3, 21) * 0.2))
    });
    let gate = arched(0xFF4A4A50, |x, y| {
        if x % 5 == 2 || (18..=19).contains(&y) { scale(0xFF7A7E86, 0.9 + noise(x, y, 22) * 0.2) } else { 0xFF121418 }
    });
    let way_up = arched(0xFF6A6A70, |x, y| {
        // Stairs climbing to the left, lit from above.
        let step = 12 + (x / 4) * 3;
        if y >= step {
            return if y == step { 0xFFB0B0B8 } else { scale(0xFF7A7A82, 0.85 + noise(x, y, 23) * 0.2) };
        }
        mix(0xFF4A5A4A, 0xFF101414, (y as f32 / DOOR_H as f32).min(1.0))
    });
    let way_on = arched(0xFF4A5A70, |x, y| {
        let (dx, dy) = (x as f32 - 15.5, y as f32 - 26.0);
        let k = ((dx * dx + dy * dy).sqrt() / 18.0).min(1.0);
        mix(0xFFB8D8FF, 0xFF0E1420, k)
    });
    Art {
        tiles: std::array::from_fn(|i| tiles(&THEMES[i], i as u32 * 10)),
        caves: std::array::from_fn(|i| tiles(&THEMES[i].cave(), i as u32 * 10 + 5)),
        frames: [
            frame(false, &STAND, 0),
            frame(true, &STAND, 0),
            frame(false, &STRIDE, 0),
            frame(false, &PASS, 1),
            frame(false, &STAND, 0),
            frame(false, &PASS, 1),
            frame(false, &AIR, 0),
            frame(true, &STAND, 1),
        ],
        pack: letters(&PACK, 5),
        critter: letters(&CRITTER, 16),
        lock: letters(&LOCK, 8),
        door,
        gate,
        portal: arched(0xFF4A3A60, swirl(0xFF2A1440, 0xFFC890FF)),
        loop_portal: arched(0xFF6A4A30, swirl(0xFF40200A, 0xFFFFB050)),
        way_up,
        way_on,
    }
}
