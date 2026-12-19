//! The file objects' pixel art, 32 by 32, one shape per kind so the kinds differ by outline alone (not only by
//! color): an image is a framed painting on an easel (its canvas shows the file's thumbnail), a video a television
//! with antennas (its screen shows the video's thumbnail), audio a speaker tower (a window above its driver shows
//! the cover), an archive a chest with a domed lid, a document a scroll between two rods,
//! code a terminal with a keyboard, anything else a crate. Drawn by small procedures, outlined dark so they read on
//! any ground. Built once per process.

use filemar_fs::tree::FileClass;
use filemar_view::art::{Tex, mix, noise, scale};
use std::sync::OnceLock;

/// A sprite's size (pixels).
pub(super) const SIZE: usize = 32;
/// A part of a sprite (pixels).
#[derive(Clone, Copy)]
pub(super) struct SpriteArea {
    pub(crate) left: usize,
    pub(crate) top: usize,
    pub(crate) w: usize,
    pub(crate) h: usize,
}

/// Where a painting's canvas, a television's screen and a speaker's cover window lie in their sprites.
const CANVAS: SpriteArea = SpriteArea { left: 7, top: 6, w: 18, h: 14 };
const SCREEN: SpriteArea = SpriteArea { left: 5, top: 11, w: 17, h: 14 };
const COVER: SpriteArea = SpriteArea { left: 10, top: 3, w: 12, h: 11 };

const OUTLINE: u32 = 0xFF1B1E24;

/// The file objects, one per shape.
pub(super) struct Sprites {
    scroll: Tex,
    terminal: Tex,
    painting: Tex,
    speaker: Tex,
    television: Tex,
    chest: Tex,
    crate_box: Tex,
}

impl Sprites {
    /// The object of files of `class`.
    pub(crate) fn of(&self, class: FileClass) -> &Tex {
        match class {
            FileClass::Document => &self.scroll,
            FileClass::Code => &self.terminal,
            FileClass::Image => &self.painting,
            FileClass::Audio => &self.speaker,
            FileClass::Video => &self.television,
            FileClass::Archive => &self.chest,
            FileClass::Binary | FileClass::Other => &self.crate_box,
        }
    }

    /// Where the object of files of `class` shows the file's picture (its thumbnail, a video's frame, an album's
    /// cover); `None`: it shows none.
    pub(crate) fn picture_area(&self, class: FileClass) -> Option<SpriteArea> {
        match class {
            FileClass::Image => Some(CANVAS),
            FileClass::Video => Some(SCREEN),
            FileClass::Audio => Some(COVER),
            FileClass::Document | FileClass::Code | FileClass::Archive | FileClass::Binary | FileClass::Other => None,
        }
    }
}

pub(super) fn sprites() -> &'static Sprites {
    // Made on first use; process-wide because the sprites are the same for every tab.
    static SPRITES: OnceLock<Sprites> = OnceLock::new();
    SPRITES.get_or_init(|| Sprites {
        scroll: outlined(scroll()),
        terminal: outlined(terminal()),
        painting: outlined(painting()),
        speaker: outlined(speaker()),
        television: outlined(television()),
        chest: outlined(chest()),
        crate_box: outlined(crate_box()),
    })
}

/// A blank sprite to draw on.
struct Pen {
    px: Vec<u32>,
}

impl Pen {
    fn new() -> Pen {
        Pen { px: vec![0; SIZE * SIZE] }
    }

    fn put(&mut self, x: i32, y: i32, c: u32) {
        if (0..SIZE as i32).contains(&x) && (0..SIZE as i32).contains(&y) {
            self.px[y as usize * SIZE + x as usize] = c;
        }
    }

    /// Fills `x0..x1`, `y0..y1` with `f(x, y)`.
    fn rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, f: impl Fn(i32, i32) -> u32) {
        for y in y0..y1 {
            for x in x0..x1 {
                self.put(x, y, f(x, y));
            }
        }
    }

    fn line(&mut self, (x0, y0): (i32, i32), (x1, y1): (i32, i32), c: u32) {
        let n = (x1 - x0).abs().max((y1 - y0).abs()).max(1);
        for k in 0..=n {
            self.put(x0 + (x1 - x0) * k / n, y0 + (y1 - y0) * k / n, c);
        }
    }

    /// A disk around `(cx, cy)` of radius `r` colored by `f(distance)`.
    fn disk(&mut self, cx: f32, cy: f32, r: f32, f: impl Fn(f32) -> u32) {
        for y in 0..SIZE as i32 {
            for x in 0..SIZE as i32 {
                let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
                if d <= r {
                    self.put(x, y, f(d));
                }
            }
        }
    }

    fn tex(self) -> Tex {
        Tex { px: self.px, w: SIZE, h: SIZE }
    }
}

/// `t` with a dark outline around everything that is not see-through.
fn outlined(t: Tex) -> Tex {
    let solid = |x: i32, y: i32| {
        (0..SIZE as i32).contains(&x)
            && (0..SIZE as i32).contains(&y)
            && t.px[y as usize * SIZE + x as usize] >> 24 != 0
    };
    let mut px = t.px.clone();
    for y in 0..SIZE as i32 {
        for x in 0..SIZE as i32 {
            let near = [(-1, 0), (1, 0), (0, -1), (0, 1)].iter().any(|&(dx, dy)| solid(x + dx, y + dy));
            if !solid(x, y) && near {
                px[y as usize * SIZE + x as usize] = OUTLINE;
            }
        }
    }
    Tex { px, ..t }
}

fn wood(base: u32, x: i32, y: i32, seed: u32) -> u32 {
    let grain = if (y + (x / 7) % 2) % 4 == 0 { 0.82 } else { 1.0 };
    scale(base, grain * (0.92 + noise(x as usize, y as usize / 2, seed) * 0.14))
}

/// A framed painting on an easel; its canvas (see [`CANVAS`]) holds a placeholder until a thumbnail covers it.
fn painting() -> Tex {
    let mut p = Pen::new();
    let leg = 0xFF7A5230;
    p.line((10, 31), (14, 20), leg);
    p.line((11, 31), (15, 20), leg);
    p.line((22, 31), (18, 20), leg);
    p.line((21, 31), (17, 20), leg);
    p.line((16, 22), (16, 31), scale(leg, 0.8));
    let (cx, cy, cw, ch) = (CANVAS.left as i32, CANVAS.top as i32, CANVAS.w as i32, CANVAS.h as i32);
    p.rect(cx - 3, cy - 3, cx + cw + 3, cy + ch + 3, |x, y| {
        let edge = x == cx - 3 || y == cy - 3 || x == cx + cw + 2 || y == cy + ch + 2;
        if edge { 0xFF8A6420 } else { scale(0xFFD8A83A, 0.9 + noise(x as usize, y as usize, 91) * 0.2) }
    });
    p.rect(cx - 1, cy - 1, cx + cw + 1, cy + ch + 1, |_, _| 0xFF6A4A18);
    p.rect(cx, cy, cx + cw, cy + ch, |x, y| placeholder(x - cx, y - cy));
    p.rect(cx - 4, cy + ch + 3, cx + cw + 4, cy + ch + 5, |x, y| wood(0xFF8A5A30, x, y, 92));
    p.tex()
}

/// The canvas of a painting whose thumbnail is not there (yet): a plain hatched sketch.
pub(super) fn placeholder(x: i32, y: i32) -> u32 {
    let hatch = (x + y) % 4 == 0;
    if hatch { 0xFFC8C4B8 } else { 0xFFE4E0D4 }
}

/// A television with two antennas, a rounded case, a screen with a play mark, knobs and feet.
fn television() -> Tex {
    let mut p = Pen::new();
    let case = 0xFF4A4650;
    p.line((15, 9), (8, 1), 0xFF9A9AA4);
    p.line((17, 9), (24, 1), 0xFF9A9AA4);
    p.rect(3, 9, 29, 27, |x, y| {
        let corner = (x == 3 || x == 28) && (y == 9 || y == 26);
        if corner { 0 } else { scale(case, 0.92 + noise(x as usize, y as usize, 93) * 0.12) }
    });
    p.rect(5, 11, 22, 25, |x, y| mix(0xFF2A4A78, 0xFF6A9AD8, (y - 11) as f32 / 14.0 + (x % 3) as f32 * 0.02));
    for k in 0..4 {
        p.line((11 + k, 14 + k), (11 + k, 21 - k), 0xFFF0F0F0);
    }
    p.disk(25.5, 14.5, 1.6, |_| 0xFFD8C060);
    p.disk(25.5, 20.5, 1.6, |_| 0xFFB0B0B8);
    p.rect(6, 27, 9, 30, |_, _| 0xFF2A282E);
    p.rect(23, 27, 26, 30, |_, _| 0xFF2A282E);
    p.tex()
}

/// A tall speaker box with a window for the cover (see [`COVER`]) above a large driver.
fn speaker() -> Tex {
    let mut p = Pen::new();
    p.rect(8, 1, 24, 32, |x, y| wood(0xFF3A2E26, x, y, 94));
    let (cx, cy, cw, ch) = (COVER.left as i32, COVER.top as i32, COVER.w as i32, COVER.h as i32);
    p.rect(cx - 1, cy - 1, cx + cw + 1, cy + ch + 1, |_, _| 0xFF8A8A92);
    p.rect(cx, cy, cx + cw, cy + ch, |x, y| placeholder(x - cx, y - cy));
    p.disk(15.5, 21.5, 6.4, |d| match d {
        d if d > 5.5 => 0xFF9A9AA2,
        d if d > 4.0 => 0xFF2A2A30,
        d if d > 2.0 => 0xFF4A4A52,
        _ => 0xFFB8B8C0,
    });
    p.tex()
}

/// A chest: a domed lid, planks, metal bands and a lock plate.
fn chest() -> Tex {
    let mut p = Pen::new();
    let base = 0xFF8A5A2E;
    p.rect(3, 15, 29, 31, |x, y| if (y - 15) % 5 == 4 { scale(base, 0.7) } else { wood(base, x, y, 95) });
    for y in 6..15 {
        let k = (15 - y) as f32 / 9.0;
        let half = (13.0 * (1.0 - k * k).sqrt()) as i32;
        p.rect(16 - half, y, 16 + half, y + 1, |x, yy| wood(scale(base, 1.1), x, yy, 96));
    }
    for bx in [7, 24] {
        p.rect(bx, 7, bx + 2, 31, |_, y| if y < 15 && y < 9 - (bx - 16).abs() / 6 { 0 } else { 0xFFD8B040 });
    }
    p.rect(3, 14, 29, 16, |_, _| 0xFFB08A30);
    p.rect(14, 15, 19, 20, |_, _| 0xFFE8C850);
    p.put(16, 17, OUTLINE);
    p.put(16, 18, OUTLINE);
    p.tex()
}

/// A scroll of paper with lines of text between a rod at the top and one at the bottom.
fn scroll() -> Tex {
    let mut p = Pen::new();
    p.rect(9, 5, 23, 28, |x, y| scale(0xFFF0E6C8, 0.95 + noise(x as usize, y as usize, 97) * 0.06));
    for y in (8..26).step_by(3) {
        let end = 20 - (y * 7 % 5);
        p.rect(11, y, end, y + 1, |_, _| 0xFF8A8478);
    }
    for (y0, y1) in [(2, 5), (28, 31)] {
        p.rect(6, y0, 26, y1, |x, y| wood(0xFF7A4A24, x, y, 98));
        p.rect(4, y0, 6, y1, |_, _| 0xFFD8B040);
        p.rect(26, y0, 28, y1, |_, _| 0xFFD8B040);
    }
    p.tex()
}

/// A terminal: a monitor with a prompt on a dark screen, its stand, and a keyboard in front.
fn terminal() -> Tex {
    let mut p = Pen::new();
    p.rect(4, 2, 28, 21, |_, _| 0xFF2A2E36);
    p.rect(6, 4, 26, 19, |_, _| 0xFF0C120E);
    let green = 0xFF5AE07A;
    for (y, len) in [(6, 9), (9, 13), (12, 6)] {
        p.rect(8, y, 8 + len, y + 1, |x, _| if x % 4 == 3 { 0xFF0C120E } else { scale(green, 0.7) });
    }
    p.line((8, 15), (10, 16), green);
    p.line((10, 16), (8, 17), green);
    p.rect(12, 17, 16, 18, |_, _| green);
    p.rect(14, 21, 18, 25, |_, _| 0xFF3A3E46);
    p.rect(10, 24, 22, 25, |_, _| 0xFF3A3E46);
    p.rect(2, 26, 30, 31, |x, y| if x % 3 == 0 || y == 28 { 0xFF8A8E96 } else { 0xFFC8CCD4 });
    p.tex()
}

/// A wooden crate with a frame and crossed slats.
fn crate_box() -> Tex {
    let mut p = Pen::new();
    let base = 0xFFC8A060;
    p.rect(4, 8, 28, 32, |x, y| {
        let (dx, dy) = (x - 4, y - 8);
        let frame = !(2..=21).contains(&dx) || !(2..=21).contains(&dy);
        let slat = (dx - dy).abs() < 2 || (dx + dy - 23).abs() < 2;
        let c = if frame || slat { scale(base, 0.68) } else { base };
        wood(c, x, y, 99)
    });
    p.tex()
}
