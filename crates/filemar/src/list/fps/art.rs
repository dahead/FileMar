//! The world's art, all of it made here: wall, floor and ceiling textures drawn by small procedures (five themes:
//! stone, brick, tech panels, wood, warehouse steel), the doors (a wooden folder door, the green exit, archways to
//! wings, a portal for links, an elevator for drives) and 16-pixel sprites for the file classes, the weapons the
//! player holds and the tag marker. Built once per process; pixels are `0xAARRGGBB` (alpha 0: see-through).

use filemar_core::scape::class::FileClass;
use std::sync::OnceLock;

/// Texture side (pixels).
pub const TEX: usize = 32;
/// Sprite side (pixels).
pub const SPRITE: usize = 16;
/// The color the tagger's stripe and the marker get from the theme's accent (replaced when drawing).
pub const ACCENT_KEY: u32 = 0xFF00FF01;

pub struct Tex {
    pub px: Vec<u32>,
    pub w: usize,
    pub h: usize,
}

impl Tex {
    /// The pixel at `(u, v)` in 0..1.
    #[inline]
    pub fn at(&self, u: f32, v: f32) -> u32 {
        let x = ((u * self.w as f32) as usize).min(self.w - 1);
        let y = ((v * self.h as f32) as usize).min(self.h - 1);
        self.px[y * self.w + x]
    }
}

/// The world themes (a room's dominant kind of file picks one).
pub const THEMES: usize = 5;
pub const STONE: usize = 0;
pub const BRICK: usize = 1;
pub const TECH: usize = 2;
pub const WOOD: usize = 3;
pub const STEEL: usize = 4;

/// The kinds of doors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoorKind {
    Folder,
    /// A hidden folder: a door that looks almost like the wall.
    Secret,
    /// A link to a folder.
    Portal,
    /// A drive in "This PC".
    Elevator,
    Exit,
    Wing,
    Back,
}

pub struct Art {
    pub walls: [Tex; THEMES],
    pub floors: [Tex; THEMES],
    pub ceilings: [Tex; THEMES],
    pub door: Tex,
    pub exit: Tex,
    pub arch: Tex,
    pub portal: Tex,
    pub elevator: Tex,
    /// By [`class_index`].
    pub sprites: [Tex; 8],
    /// What the player holds, by `Weapon::index`.
    pub weapons: [Tex; 4],
    pub marker: Tex,
}

pub fn art() -> &'static Art {
    static ART: OnceLock<Art> = OnceLock::new();
    ART.get_or_init(build)
}

/// The theme of a room whose files are mostly of class `c` (`None`: no files).
pub fn theme_of(c: Option<FileClass>) -> usize {
    match c {
        Some(FileClass::Document) => BRICK,
        Some(FileClass::Code | FileClass::Binary) => TECH,
        Some(FileClass::Image | FileClass::Audio | FileClass::Video) => WOOD,
        Some(FileClass::Archive) => STEEL,
        Some(FileClass::Other) | None => STONE,
    }
}

pub fn class_index(c: FileClass) -> usize {
    match c {
        FileClass::Document => 0,
        FileClass::Code => 1,
        FileClass::Image => 2,
        FileClass::Audio => 3,
        FileClass::Video => 4,
        FileClass::Archive => 5,
        FileClass::Binary => 6,
        FileClass::Other => 7,
    }
}

/// A value 0..1 that looks random but is the same for the same arguments.
fn noise(x: usize, y: usize, seed: u32) -> f32 {
    let mut h =
        (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFFFF) as f32 / 65535.0
}

/// `rgb` with each channel times `f`.
pub fn scale(rgb: u32, f: f32) -> u32 {
    let c = |s: u32| ((((rgb >> s) & 0xFF) as f32 * f).clamp(0.0, 255.0) as u32) << s;
    0xFF00_0000 | c(16) | c(8) | c(0)
}

/// `rgb` with each channel times `f / 256` (integer math, for the per-pixel passes).
#[inline]
pub fn shade(rgb: u32, f: u32) -> u32 {
    let rb = (((rgb & 0x00FF_00FF) * f) >> 8) & 0x00FF_00FF;
    let g = (((rgb & 0x0000_FF00) * f) >> 8) & 0x0000_FF00;
    0xFF00_0000 | rb | g
}

/// `a` mixed towards `b` by `t`.
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let c = |s: u32| {
        let (x, y) = (((a >> s) & 0xFF) as f32, ((b >> s) & 0xFF) as f32);
        ((x + (y - x) * t).clamp(0.0, 255.0) as u32) << s
    };
    0xFF00_0000 | c(16) | c(8) | c(0)
}

fn tex(f: impl Fn(usize, usize) -> u32) -> Tex {
    let mut px = Vec::with_capacity(TEX * TEX);
    for y in 0..TEX {
        for x in 0..TEX {
            px.push(f(x, y));
        }
    }
    Tex { px, w: TEX, h: TEX }
}

/// Blocks of `bw` by `bh` pixels, every second row shifted by half a block, with mortar lines.
fn blocks(base: u32, mortar: u32, bw: usize, bh: usize, rough: f32, seed: u32) -> Tex {
    tex(|x, y| {
        let row = y / bh;
        let xs = x + if row % 2 == 1 { bw / 2 } else { 0 };
        let (bx, by) = (xs % bw, y % bh);
        if bx == 0 || by == 0 {
            return mortar;
        }
        let block = noise(xs / bw, row, seed) * 0.25 + 0.88;
        let grain = 1.0 + (noise(x, y, seed + 1) - 0.5) * rough;
        let edge = if by == 1 || bx == 1 {
            1.12
        } else if by == bh - 1 {
            0.85
        } else {
            1.0
        };
        scale(base, block * grain * edge)
    })
}

/// Square panels with a light upper left and a dark lower right edge, rivets in the corners.
fn panels(base: u32, size: usize, seed: u32) -> Tex {
    tex(|x, y| {
        let (px, py) = (x % size, y % size);
        let f = if px == 0 || py == 0 {
            1.3
        } else if px == size - 1 || py == size - 1 {
            0.6
        } else if (px == 2 || px == size - 3) && (py == 2 || py == size - 3) {
            1.5
        } else {
            0.95 + noise(x, y, seed) * 0.1
        };
        scale(base, f)
    })
}

/// Vertical boards `bw` wide with grain and a dark gap between them.
fn boards(base: u32, bw: usize, seed: u32) -> Tex {
    tex(|x, y| {
        let board = x / bw;
        if x % bw == 0 {
            return scale(base, 0.45);
        }
        let grain = ((y as f32 * 0.7 + noise(board, 0, seed) * 9.0).sin() * 0.06) + noise(x, y, seed) * 0.12;
        scale(base, 0.85 + noise(board, 1, seed) * 0.2 + grain)
    })
}

/// A ceiling tile with a lamp in its middle.
fn ceiling(base: u32, lamp: u32) -> Tex {
    tex(|x, y| {
        let (dx, dy) = (x as i32 - 15, y as i32 - 15);
        if dx.abs() <= 3 && dy.abs() <= 3 {
            return lamp;
        }
        if x % 16 == 0 || y % 16 == 0 {
            return scale(base, 0.7);
        }
        scale(base, 0.95 + noise(x, y, 7) * 0.1)
    })
}

fn build() -> Art {
    let walls = [
        blocks(0xFF7A7D80, 0xFF4A4C50, 16, 8, 0.25, 1),
        blocks(0xFF8E4A36, 0xFF5E5A52, 8, 4, 0.2, 2),
        panels(0xFF4A6278, 16, 3),
        boards(0xFF8A5E36, 8, 4),
        tex(|x, y| {
            let ridge = if x % 4 == 0 {
                1.25
            } else if x % 4 == 3 {
                0.75
            } else {
                1.0
            };
            let rust = if noise(x / 3, y / 3, 5) > 0.92 { 0.7 } else { 1.0 };
            scale(0xFF6B7468, ridge * rust * (0.95 + noise(x, y, 5) * 0.1))
        }),
    ];
    let floors = [
        blocks(0xFF5C5E60, 0xFF3A3B3D, 16, 16, 0.2, 11),
        tex(|x, y| scale(0xFF6E3A34, 0.85 + noise(x / 2, y / 2, 12) * 0.25)),
        tex(|x, y| if x % 4 == 0 || y % 4 == 0 { 0xFF2A2E33 } else { scale(0xFF5A626B, 0.9 + noise(x, y, 13) * 0.2) }),
        tex(|x, y| {
            let plank = (y / 6, x / 16 + (y / 6) % 2);
            if y % 6 == 0 || (x + (y / 6 % 2) * 8) % 16 == 0 {
                0xFF3E2814
            } else {
                scale(0xFF7A5230, 0.85 + noise(plank.0, plank.1, 14) * 0.25 + noise(x, y, 14) * 0.08)
            }
        }),
        tex(|x, y| scale(0xFF606258, 0.85 + noise(x, y, 15) * 0.2 + noise(x / 8, y / 8, 16) * 0.1)),
    ];
    let ceilings = [
        ceiling(0xFF3C3D40, 0xFFF0E6C0),
        ceiling(0xFF4A3C34, 0xFFF2D8A0),
        ceiling(0xFF2C3440, 0xFFBFE6FF),
        ceiling(0xFF4A3828, 0xFFF2D8A0),
        ceiling(0xFF34383A, 0xFFE8F0D0),
    ];
    let door = tex(|x, y| {
        if !(2..=29).contains(&x) || y < 2 {
            return 0xFF2E2A26; // frame
        }
        if (24..=26).contains(&x) && (15..=18).contains(&y) {
            return 0xFFD8C060; // handle
        }
        let brace = (7..=9).contains(&y) || (23..=25).contains(&y);
        let base = if brace { 0xFF5A3A1C } else { 0xFF8A5A2E };
        let gap = if (x - 2) % 7 == 0 { 0.55 } else { 1.0 };
        scale(base, gap * (0.88 + noise(x, y / 3, 21) * 0.2))
    });
    let exit = tex(|x, y| {
        if !(2..=29).contains(&x) || y < 2 {
            return 0xFF1E2A22;
        }
        if (14..=16).contains(&y) && (5..=26).contains(&x) {
            return 0xFFC8CCD0; // push bar
        }
        scale(0xFF2E7A48, if y % 6 == 0 { 0.75 } else { 0.95 + noise(x, y, 22) * 0.1 })
    });
    let arch = tex(|x, y| {
        let edge = x.min(TEX - 1 - x).min(y);
        if edge < 2 {
            return scale(0xFF8A8C90, 0.9 + noise(x, y, 23) * 0.2);
        }
        scale(0xFF101114, 0.6 + (y as f32 / TEX as f32) * 0.8)
    });
    let portal = tex(|x, y| {
        let (dx, dy) = (x as f32 - 15.5, y as f32 - 15.5);
        let (r, a) = ((dx * dx + dy * dy).sqrt(), dy.atan2(dx));
        let swirl = ((r * 0.7 + a * 2.0).sin() * 0.5 + 0.5) * (1.0 - (r / 24.0).min(1.0));
        mix(0xFF2A1440, 0xFFC890FF, swirl)
    });
    let elevator = tex(|x, y| {
        if !(2..=29).contains(&x) || y < 2 || x == 15 || x == 16 {
            return 0xFF2A2D31;
        }
        if y == 4 && (6..=25).contains(&x) {
            return 0xFFE8B040; // floor indicator
        }
        scale(0xFF9AA2AC, 0.85 + noise(x, y / 4, 24) * 0.2)
    });
    Art {
        walls,
        floors,
        ceilings,
        door,
        exit,
        arch,
        portal,
        elevator,
        sprites: SPRITES.map(sprite),
        weapons: [&HAND, &TAGGER, &BEAM, &GRABBER].map(|rows| pixel_art(rows, 24)),
        marker: pixel_art(&MARKER, 8),
    }
}

/// The color of a pixel art letter (`.`: see-through).
fn color(c: u8) -> u32 {
    match c {
        b'#' => 0xFF1A1A1C,
        b'w' => 0xFFEDEDE4,
        b'k' => 0xFF5A5A5A,
        b'g' => 0xFF3FBF5A,
        b'b' => 0xFF5AA0E6,
        b'y' => 0xFFF2C230,
        b's' => 0xFF8A8F98,
        b'S' => 0xFF50555C,
        b'f' => 0xFF7A4E2A,
        b'o' => 0xFFE07B28,
        b'r' => 0xFFC23B30,
        b'p' => 0xFF8D5BD0,
        b'c' => 0xFF47D7E8,
        b'm' => 0xFF6B7078,
        b'M' => 0xFFA8AEB8,
        b'n' => 0xFF8A5A30,
        b'N' => 0xFF5A3818,
        b'h' => 0xFFFFFFFF,
        b'z' => 0xFF101010,
        b'l' => 0xFF9AB03A,
        b'a' => ACCENT_KEY,
        _ => 0,
    }
}

fn pixel_art(rows: &[&str], w: usize) -> Tex {
    let mut px = Vec::with_capacity(w * rows.len());
    for row in rows {
        let bytes = row.as_bytes();
        px.extend((0..w).map(|x| bytes.get(x).map_or(0, |&c| color(c))));
    }
    Tex { px, w, h: rows.len() }
}

fn sprite(rows: [&str; SPRITE]) -> Tex {
    pixel_art(&rows, SPRITE)
}

/// Document, code, image, audio, video, archive, binary, other.
const SPRITES: [[&str; SPRITE]; 8] = [
    [
        "..##########....",
        "..#wwwwwwww##...",
        "..#wkkkkkkw#w#..",
        "..#wwwwwwww####.",
        "..#wkkkkkkkkkw#.",
        "..#wwwwwwwwwww#.",
        "..#wkkkkkkkkkw#.",
        "..#wwwwwwwwwww#.",
        "..#wkkkkkkkkkw#.",
        "..#wwwwwwwwwww#.",
        "..#wkkkkkkwwww#.",
        "..#wwwwwwwwwww#.",
        "..#############.",
        "......#ss#......",
        "....########....",
        "....########....",
    ],
    [
        "................",
        ".##############.",
        ".#zzzzzzzzzzzz#.",
        ".#zggzgggzzzzz#.",
        ".#zzzggggggzzz#.",
        ".#zgggzzzzzzzz#.",
        ".#zzzzggggzzzz#.",
        ".#zgggggzzzzzz#.",
        ".#zzzzzzzzzzgz#.",
        ".##############.",
        "......#ss#......",
        "......#ss#......",
        "....########....",
        "...#ssssssss#...",
        "...##########...",
        "................",
    ],
    [
        ".##############.",
        ".#ffffffffffff#.",
        ".#fbbbbbbbyybf#.",
        ".#fbbbbbbbyybf#.",
        ".#fbbbbbbbbbbf#.",
        ".#fbbbggbbbbbf#.",
        ".#fbbggggbbggf#.",
        ".#fggggggggggf#.",
        ".#flllgggglllf#.",
        ".#ffffffffffff#.",
        ".##############.",
        "...#N#....#N#...",
        "...#N#....#N#...",
        "..#N#......#N#..",
        "..#N#......#N#..",
        ".##N#......#N##.",
    ],
    [
        "...##########...",
        "...#NNNNNNNN#...",
        "...#NnnnnnnN#...",
        "...#Nn#zz#nN#...",
        "...#N#zSSz#N#...",
        "...#N#zSSz#N#...",
        "...#Nn#zz#nN#...",
        "...#NnnnnnnN#...",
        "...#Nn####nN#...",
        "...#N#zzzz#N#...",
        "...#N#zSSz#N#...",
        "...#N#zSSz#N#...",
        "...#N#zzzz#N#...",
        "...#Nn####nN#...",
        "...#NNNNNNNN#...",
        "...##########...",
    ],
    [
        "....#......#....",
        ".....#....#.....",
        "......#..#......",
        ".##############.",
        ".#mmmmmmmmmmmm#.",
        ".#m#########mm#.",
        ".#m#ckckcckmMm#.",
        ".#m#kcckkckmrm#.",
        ".#m#ckkcckcmMm#.",
        ".#m#kckckkcmMm#.",
        ".#m#########mm#.",
        ".#mmmmmmmmmmmm#.",
        ".##############.",
        "...##......##...",
        "...##......##...",
        "................",
    ],
    [
        "################",
        "#nnnnnnnnnnnnnn#",
        "#n#nnnnnnnnnn#n#",
        "#nn#nnnnnnnn#nn#",
        "#nnn#nnnnnn#nnn#",
        "#NNNN#NNNN#NNNN#",
        "#nnnnn#nn#nnnnn#",
        "#nnnnnn##nnnnnn#",
        "#nnnnnn##nnnnnn#",
        "#nnnnn#nn#nnnnn#",
        "#NNNN#NNNN#NNNN#",
        "#nnn#nnnnnn#nnn#",
        "#nn#nnnnnnnn#nn#",
        "#n#nnnnnnnnnn#n#",
        "#nnnnnnnnnnnnnn#",
        "################",
    ],
    [
        "................",
        "...s.s.s.s.s....",
        "..##########....",
        "s.#zzzzzzzz#.s..",
        "..#zSSSSSSz#....",
        "s.#zSccccSz#.s..",
        "..#zSczzcSz#....",
        "s.#zSczzcSz#.s..",
        "..#zSccccSz#....",
        "s.#zSSSSSSz#.s..",
        "..#zzzzzzzz#....",
        "..##########....",
        "...s.s.s.s.s....",
        "......#ss#......",
        "....########....",
        "....#SSSSSS#....",
    ],
    [
        "....########....",
        "...#NnnnnnnN#...",
        "..#Nnnnnnnnnn#..",
        "..#ssssssssss#..",
        "..#NnnnnnnnnN#..",
        "..#Nnnnnnnnnn#..",
        "..#Nnnnnnnnnn#..",
        "..#ssssssssss#..",
        "..#NnnnnnnnnN#..",
        "..#Nnnnnnnnnn#..",
        "..#Nnnnnnnnnn#..",
        "..#ssssssssss#..",
        "..#NnnnnnnnnN#..",
        "..#Nnnnnnnnnn#..",
        "...#NnnnnnnN#...",
        "....########....",
    ],
];

/// The hand, seen from behind: a glove pointing ahead with an accent cuff.
const HAND: [&str; 16] = [
    "..........##............",
    ".........#ww#...........",
    ".........#ww#...........",
    ".........#ww#...........",
    ".........#ww#.##........",
    ".........#ww##ww##......",
    "......##.#wwwwwwwww#....",
    ".....#ww##wwwwwwwww#....",
    ".....#wwwwwwwwwwwwk#....",
    "......#wwwwwwwwwwwk#....",
    "......#wwwwwwwwwwkk#....",
    ".......#wwwwwwwwkk#.....",
    ".......#aaaaaaaaaa#.....",
    ".......#SSSSSSSSSS#.....",
    ".......#SmmmmmmmmS#.....",
    ".......#SSSSSSSSSS#.....",
];

/// The beam gun, seen from behind: a long barrel with glowing coils and an accent stripe.
const BEAM: [&str; 16] = [
    "...........##...........",
    "..........#cc#..........",
    "..........#hc#..........",
    ".........#mccm#.........",
    ".........#MmmM#.........",
    "........#cMMMMc#........",
    "........#mMMMMm#........",
    ".......#cMMMMMMc#.......",
    ".......#mMMMMMMm#.......",
    "......#cMMMMMMMMc#......",
    "......#mMMaaaaMMm#......",
    ".....#MMMMMMMMMMMM#.....",
    ".....#mmmmmmmmmmmm#.....",
    "......#SSSSSSSSSS#......",
    "......#SmmmmmmmmS#......",
    ".......#SSSSSSSS#.......",
];

/// The grabber, seen from behind: two orange prongs around a glowing core.
const GRABBER: [&str; 16] = [
    "....##..........##......",
    "...#oo#........#oo#.....",
    "....#oo#......#oo#......",
    ".....#oo#.##.#oo#.......",
    "......#oo#cc#oo#........",
    ".......#oMchMo#.........",
    "......#MMMccMMM#........",
    ".....#mMMMMMMMMm#.......",
    ".....#mMMaaaaMMm#.......",
    ".....#mMMMMMMMMm#.......",
    "......#mmmmmmmm#........",
    "......#SSSSSSSS#........",
    "......#SmmmmmmS#........",
    "......#SSSSSSSS#........",
    ".......#SmmmmS#.........",
    ".......#SSSSSS#.........",
];

/// The selector, seen from behind: a boxy label gun with a lens on top and an accent stripe.
const TAGGER: [&str; 16] = [
    "..........####..........",
    ".........#cccc#.........",
    ".........#chcc#.........",
    "........##cccc##........",
    ".......#mmmmmmmm#.......",
    "......#mMMMMMMMMm#......",
    ".....#mMMaaaaaaMMm#.....",
    ".....#mMMMMMMMMMMm#.....",
    ".....#mMMMMMMMMMMm#.....",
    ".....#mmmmmmmmmmmm#.....",
    "......#SSSSSSSSSS#......",
    "......#SmmmmmmmmS#......",
    ".......#SSSSSSSS#.......",
    ".......#SmmmmmmS#.......",
    "........#SSSSSS#........",
    "........#SSSSSS#........",
];

/// The tag marker floating above a selected item.
const MARKER: [&str; 8] =
    ["...##...", "..#aa#..", ".#aaaa#.", "#aaaaaa#", ".#aaaa#.", "..#aa#..", "...##...", "........"];
