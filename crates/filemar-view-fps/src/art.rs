//! The world's art, all of it made here: wall, floor and ceiling textures drawn by small procedures (five themes:
//! stone, brick, tech panels, wood, warehouse steel), the doors (a wooden folder door, the green exit, archways to
//! wings, a portal for links, an elevator for drives) and, from the letters in `pixels`, the 16-pixel sprites of the
//! file classes, the weapons the player holds and the tag marker. Built once per process; pixels are `0xAARRGGBB`
//! (alpha 0: see-through).

use super::pixels;
use crate::model::Weapon;
use filemar_fs::tree::FileClass;
pub(crate) use filemar_view::art::{ACCENT_KEY, Tex, mix, noise, scale, shade};
use std::sync::OnceLock;

/// Texture side (pixels).
pub(crate) const TEX: usize = 32;
/// Sprite side (pixels).
pub(crate) const SPRITE: usize = 16;

/// The world's themes: what a room's walls, floor and ceiling are made of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum RoomTheme {
    #[default]
    Stone,
    Brick,
    /// Tech panels.
    Tech,
    Wood,
    /// Warehouse steel.
    Steel,
}

impl RoomTheme {
    /// The theme of a room whose files are mostly of class `c` (`None`: no files).
    pub(crate) fn of(c: Option<FileClass>) -> RoomTheme {
        match c {
            Some(FileClass::Document) => RoomTheme::Brick,
            Some(FileClass::Code | FileClass::Binary) => RoomTheme::Tech,
            Some(FileClass::Image | FileClass::Audio | FileClass::Video) => RoomTheme::Wood,
            Some(FileClass::Archive) => RoomTheme::Steel,
            Some(FileClass::Other) | None => RoomTheme::Stone,
        }
    }
}

/// The kinds of doors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DoorKind {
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

/// A theme's textures.
pub(crate) struct Surfaces {
    pub(crate) wall: Tex,
    pub(crate) floor: Tex,
    pub(crate) ceiling: Tex,
}

/// The textures of every theme.
struct Themes {
    stone: Surfaces,
    brick: Surfaces,
    tech: Surfaces,
    wood: Surfaces,
    steel: Surfaces,
}

/// The file classes' sprites.
struct Sprites {
    document: Tex,
    code: Tex,
    image: Tex,
    audio: Tex,
    video: Tex,
    archive: Tex,
    binary: Tex,
    other: Tex,
}

/// What the player holds, per weapon.
struct Held {
    hand: Tex,
    selector: Tex,
    beam: Tex,
    grabber: Tex,
}

pub(crate) struct Art {
    themes: Themes,
    pub(crate) door: Tex,
    pub(crate) exit: Tex,
    pub(crate) arch: Tex,
    pub(crate) portal: Tex,
    pub(crate) elevator: Tex,
    sprites: Sprites,
    held: Held,
    pub(crate) marker: Tex,
}

impl Art {
    /// The textures of `theme`.
    pub(crate) fn surfaces(&self, theme: RoomTheme) -> &Surfaces {
        match theme {
            RoomTheme::Stone => &self.themes.stone,
            RoomTheme::Brick => &self.themes.brick,
            RoomTheme::Tech => &self.themes.tech,
            RoomTheme::Wood => &self.themes.wood,
            RoomTheme::Steel => &self.themes.steel,
        }
    }

    /// The sprite of a file of `class`.
    pub(crate) fn sprite(&self, class: FileClass) -> &Tex {
        match class {
            FileClass::Document => &self.sprites.document,
            FileClass::Code => &self.sprites.code,
            FileClass::Image => &self.sprites.image,
            FileClass::Audio => &self.sprites.audio,
            FileClass::Video => &self.sprites.video,
            FileClass::Archive => &self.sprites.archive,
            FileClass::Binary => &self.sprites.binary,
            FileClass::Other => &self.sprites.other,
        }
    }

    /// `weapon` as the player holds it.
    pub(crate) fn held(&self, weapon: Weapon) -> &Tex {
        match weapon {
            Weapon::Hand => &self.held.hand,
            Weapon::Selector => &self.held.selector,
            Weapon::Beam => &self.held.beam,
            Weapon::Grabber => &self.held.grabber,
        }
    }
}

pub(crate) fn art() -> &'static Art {
    // Made on first use; process-wide because the art is the same for every tab.
    static ART: OnceLock<Art> = OnceLock::new();
    ART.get_or_init(build)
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

/// The themes' textures.
fn themes() -> Themes {
    let stone = Surfaces {
        wall: blocks(0xFF7A7D80, 0xFF4A4C50, 16, 8, 0.25, 1),
        floor: blocks(0xFF5C5E60, 0xFF3A3B3D, 16, 16, 0.2, 11),
        ceiling: ceiling(0xFF3C3D40, 0xFFF0E6C0),
    };
    let brick = Surfaces {
        wall: blocks(0xFF8E4A36, 0xFF5E5A52, 8, 4, 0.2, 2),
        floor: tex(|x, y| scale(0xFF6E3A34, 0.85 + noise(x / 2, y / 2, 12) * 0.25)),
        ceiling: ceiling(0xFF4A3C34, 0xFFF2D8A0),
    };
    let tech = Surfaces {
        wall: panels(0xFF4A6278, 16, 3),
        floor: tex(
            |x, y| if x % 4 == 0 || y % 4 == 0 { 0xFF2A2E33 } else { scale(0xFF5A626B, 0.9 + noise(x, y, 13) * 0.2) },
        ),
        ceiling: ceiling(0xFF2C3440, 0xFFBFE6FF),
    };
    let wood = Surfaces {
        wall: boards(0xFF8A5E36, 8, 4),
        floor: tex(|x, y| {
            let plank = (y / 6, x / 16 + (y / 6) % 2);
            if y % 6 == 0 || (x + (y / 6 % 2) * 8) % 16 == 0 {
                0xFF3E2814
            } else {
                scale(0xFF7A5230, 0.85 + noise(plank.0, plank.1, 14) * 0.25 + noise(x, y, 14) * 0.08)
            }
        }),
        ceiling: ceiling(0xFF4A3828, 0xFFF2D8A0),
    };
    let steel = Surfaces {
        wall: tex(|x, y| {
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
        floor: tex(|x, y| scale(0xFF606258, 0.85 + noise(x, y, 15) * 0.2 + noise(x / 8, y / 8, 16) * 0.1)),
        ceiling: ceiling(0xFF34383A, 0xFFE8F0D0),
    };
    Themes { stone, brick, tech, wood, steel }
}

fn build() -> Art {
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
    let sprites = Sprites {
        document: sprite(pixels::DOCUMENT),
        code: sprite(pixels::CODE),
        image: sprite(pixels::IMAGE),
        audio: sprite(pixels::AUDIO),
        video: sprite(pixels::VIDEO),
        archive: sprite(pixels::ARCHIVE),
        binary: sprite(pixels::BINARY),
        other: sprite(pixels::OTHER),
    };
    let held = Held {
        hand: pixel_art(&pixels::HAND, 24),
        selector: pixel_art(&pixels::TAGGER, 24),
        beam: pixel_art(&pixels::BEAM, 24),
        grabber: pixel_art(&pixels::GRABBER, 24),
    };
    Art { themes: themes(), door, exit, arch, portal, elevator, sprites, held, marker: pixel_art(&pixels::MARKER, 8) }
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

pub(crate) fn pixel_art(rows: &[&str], w: usize) -> Tex {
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
