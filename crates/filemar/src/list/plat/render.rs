//! The level drawn into a small image on the CPU: the sky (or a cave's rock) in bands, two background layers moving
//! slower than the camera (parallax, still with reduced motion), the back row of houses on their terrace, the
//! secret areas, the ways at both ends, the signposts, the terrain (`ground`), the objects with their looks (a flag
//! on tagged ones, an outline on the one the character stands at, sparkles on new ones, weathered old ones,
//! see-through hidden ones, copies behind a stack), the character, and the closing circle of a door's transition.
//! Nothing here allocates once the image has its size.

use super::super::fps::art::{ACCENT_KEY, Tex, mix, noise, scale};
use super::art::{self, CRITTER_KEY, DOOR_H, DOOR_W, Theme, Tiles};
use filemar_core::plat::level::{GROUND, Level, TILE_PX, WAY_UP_X};

const T: f32 = TILE_PX as f32;
/// How high a secret alcove rises over the pedestals of its hidden files (tiles).
const SECRET_H: f32 = 3.5;

#[derive(Default)]
pub(super) struct Canvas {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
}

impl Canvas {
    pub fn resize(&mut self, w: usize, h: usize) {
        if (self.w, self.h) != (w, h) {
            (self.w, self.h) = (w, h);
            self.px = vec![0; w * h];
        }
    }

    /// The image as BGRA bytes (little-endian `0xAARRGGBB`).
    pub fn bgra(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.px.len() * 4);
        for &p in &self.px {
            out.extend_from_slice(&p.to_le_bytes());
        }
        out
    }
}

/// How tall an object with picture `pic` is drawn (level pixels).
pub(super) fn pic_height(pic: Pic) -> f32 {
    match pic {
        Pic::Critter(_) => 16.0 * crate::theme::plat::CRITTER_SCALE,
        _ => super::sprites::SIZE as f32,
    }
}

/// What an item shows: a file object, or a house's door.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Pic {
    /// A file: the class sprite of this art index.
    File(u8),
    /// A problem file in the cleanup mode, in this color.
    Critter(u32),
    Door,
    Gate,
    Portal,
    /// A link that leads back to a folder above.
    Loop,
}

/// Looks of an object.
pub(super) const TAGGED: u8 = 1;
pub(super) const AT: u8 = 2;
pub(super) const HIDDEN: u8 = 4;
pub(super) const RECENT: u8 = 8;
pub(super) const OLD: u8 = 16;
/// A stack of related files: copies of the front file's look show behind it.
pub(super) const STACK: u8 = 32;

/// An object as drawn this frame (image pixels relative to the level, not to the camera).
#[derive(Clone, Copy)]
pub(super) struct ObjDraw {
    pub item: u32,
    pub pic: Pic,
    /// The middle and the floor.
    pub x: f32,
    pub y: f32,
    pub look: u8,
    pub alpha: f32,
    /// A number that stays with the item (where its sparkles are).
    pub seed: u32,
    /// Seconds since its bell was rung (negative: it hangs still).
    pub ring: f32,
}

/// What the right end holds.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum WayOn {
    /// A plain end.
    None,
    /// The next part of the folder, or the next folder beside it.
    Open,
}

pub(super) struct Scene<'a> {
    pub level: &'a Level,
    pub theme: Theme,
    pub tiles: &'a Tiles,
    /// The level pixel at the image's top left.
    pub cam: (f32, f32),
    /// 1: the background layers move slower than the camera; 0: they stand still.
    pub parallax: f32,
    pub seed: u32,
    pub objects: &'a [ObjDraw],
    pub houses: &'a [super::houses::HouseDraw],
    /// The slots of the fanned-out stack's files (tiles).
    pub fanned: Option<(f32, f32)>,
    /// The paintings' pictures by item (`thumbs`).
    pub thumbs: &'a std::collections::HashMap<u32, Vec<u32>>,
    /// The character: feet (level pixels), frame, facing (-1 left), carrying.
    pub player: (f32, f32),
    pub frame: usize,
    pub facing: f32,
    pub carrying: bool,
    pub way_on: WayOn,
    /// The door transition's circle (1: open, 0: closed), around the character.
    pub iris: Option<f32>,
    pub accent: u32,
    /// Seconds, for the sparkles (they stand still while nothing moves).
    pub time: f32,
}

/// How a texture is put down.
#[derive(Clone, Copy)]
struct Ink {
    alpha: f32,
    flip: bool,
    /// Every pixel in this color (an outline).
    solid: Option<u32>,
    weathered: bool,
    accent: u32,
    critter: u32,
}

impl Ink {
    fn new(accent: u32) -> Ink {
        Ink { alpha: 1.0, flip: false, solid: None, weathered: false, accent, critter: 0 }
    }
}

pub(super) fn render(c: &mut Canvas, s: &Scene) {
    background(c, s);
    let cam = (s.cam.0.round(), s.cam.1.round());
    let (cx, cy) = cam;
    super::ground::terrace(c, s, cam);
    for h in s.houses {
        super::houses::paint(c, h, cam, s.accent);
    }
    let ground = GROUND * T - cy;
    let dark = mix(s.theme.fill, 0xFF000000, 0.55);
    for &(x0, x1) in &s.level.secrets {
        let (a, b) = (x0 * T - cx, x1 * T - cx);
        let top = (s.level.top(x0, x1) - SECRET_H) * T - cy;
        fill(c, a as i32, top as i32, b as i32, ground as i32, |x, y| {
            if noise(x, y, 41) > 0.93 { scale(dark, 1.3) } else { dark }
        });
    }
    let a = art::art();
    let ink = Ink::new(s.accent);
    blit(c, &a.way_up, WAY_UP_X * T - cx - DOOR_W as f32 / 2.0, ground - DOOR_H as f32, 1.0, ink);
    if s.way_on == WayOn::Open {
        let x = s.level.way_on_x() * T - cx - DOOR_W as f32 / 2.0;
        blit(c, &a.way_on, x, ground - DOOR_H as f32, 1.0, ink);
    }
    for p in &s.level.posts {
        post(c, p.x * T - cx, s.level.floor_at(p.x) * T - cy);
    }
    super::ground::terrain(c, s, cam);
    for o in s.objects {
        object(c, o, cam, s);
    }
    player(c, s, cam);
    if let Some(k) = s.iris {
        iris(c, (s.player.0 - cx, s.player.1 - cy - T / 2.0), k);
    }
}

/// The sky or the cave's rock, and the two silhouette layers.
fn background(c: &mut Canvas, s: &Scene) {
    let t = &s.theme;
    let (w, h) = (c.w, c.h);
    let ground = GROUND * T - s.cam.1;
    let far_x = s.cam.0 * art_parallax(s.parallax, crate::theme::plat::PARALLAX_FAR);
    let near_x = s.cam.0 * art_parallax(s.parallax, crate::theme::plat::PARALLAX_NEAR);
    let seed = (s.seed % 1000) as f32;
    for x in 0..w {
        let fx = x as f32 + far_x;
        let nx = x as f32 + near_x;
        let (far, near_top, near_bottom) = if t.cave {
            let drip = (nx * 0.09 + seed).sin().abs().powi(3) * 26.0 + noise(nx as usize / 3, 0, 7) * 6.0;
            let rise = (nx * 0.07 + seed * 1.3).sin().abs().powi(4) * 16.0;
            (h as f32, 10.0 + drip, ground - rise)
        } else {
            let far = 62.0 + 24.0 * (fx * 0.013 + seed).sin() + 14.0 * (fx * 0.031 + seed * 2.0).sin();
            let near = 26.0 + 12.0 * (nx * 0.045 + seed).sin() + 7.0 * (nx * 0.11 + seed * 0.7).sin();
            (far, -1.0, ground - near)
        };
        for y in 0..h {
            let yf = y as f32;
            let i = y * w + x;
            c.px[i] = if t.cave {
                if yf < near_top || yf >= near_bottom {
                    scale(t.near, 0.9 + noise(nx as usize / 2, y / 2, 9) * 0.2)
                } else {
                    let block = noise((fx as usize) / 12 + (y / 8) % 2, y / 8, 11);
                    let seam = y % 8 == 0 || (fx as usize + (y / 8 % 2) * 6).is_multiple_of(12);
                    if seam { scale(t.sky[0], 1.4) } else { mix(t.sky[0], t.far, 0.4 + block * 0.4) }
                }
            } else if yf >= near_bottom {
                t.near
            } else if yf >= ground - far {
                t.far
            } else {
                // Banded sky, and stars on a night sky.
                let k = ((yf / ground.max(1.0)).clamp(0.0, 1.0) * 8.0).floor() / 8.0;
                let star = t.stars && noise(fx as usize, y, 3) > 0.994;
                if star { 0xFFE8E8F0 } else { mix(t.sky[0], t.sky[1], k) }
            };
        }
    }
}

fn art_parallax(on: f32, factor: f32) -> f32 {
    if on > 0.0 { factor } else { 0.0 }
}

/// Fills the image rectangle `x0..x1`, `y0..y1` (clipped) with `f(x, y)`.
fn fill(c: &mut Canvas, x0: i32, y0: i32, x1: i32, y1: i32, f: impl Fn(usize, usize) -> u32) {
    let (x0, x1) = (x0.max(0) as usize, (x1.max(0) as usize).min(c.w));
    let (y0, y1) = (y0.max(0) as usize, (y1.max(0) as usize).min(c.h));
    for y in y0..y1 {
        for x in x0..x1 {
            c.px[y * c.w + x] = f(x, y);
        }
    }
}

/// `tex` at `scale` with its top left at `(x, y)`, nearest-neighbor.
fn blit(c: &mut Canvas, tex: &Tex, x: f32, y: f32, scale_by: f32, ink: Ink) {
    let (dw, dh) = ((tex.w as f32 * scale_by).round() as i32, (tex.h as f32 * scale_by).round() as i32);
    let (x0, y0) = (x.round() as i32, y.round() as i32);
    for dy in 0..dh {
        let py = y0 + dy;
        if py < 0 || py >= c.h as i32 {
            continue;
        }
        let sy = ((dy as f32 / scale_by) as usize).min(tex.h - 1);
        for dx in 0..dw {
            let px = x0 + dx;
            if px < 0 || px >= c.w as i32 {
                continue;
            }
            let mut sx = ((dx as f32 / scale_by) as usize).min(tex.w - 1);
            if ink.flip {
                sx = tex.w - 1 - sx;
            }
            let mut p = tex.px[sy * tex.w + sx];
            if p >> 24 == 0 {
                continue;
            }
            p = match p {
                ACCENT_KEY => ink.accent,
                CRITTER_KEY => scale(ink.critter, 0.85 + (sy as f32 / tex.h as f32) * 0.3),
                _ => p,
            };
            if let Some(solid) = ink.solid {
                p = solid;
            } else if ink.weathered {
                p = scale(mix(p, 0xFF8A8478, 0.45), 0.8);
            }
            let i = py as usize * c.w + px as usize;
            c.px[i] = if ink.alpha >= 1.0 { p } else { mix(c.px[i], p, ink.alpha.max(0.0)) };
        }
    }
}

/// Pixels `px` (rows `w` wide) with their top left at `(x, y)`, `alpha` of the way over what is there.
fn paste(c: &mut Canvas, px: &[u32], w: usize, (x, y): (i32, i32), alpha: f32) {
    for (row, line) in px.chunks_exact(w).enumerate() {
        let py = y + row as i32;
        if py < 0 || py >= c.h as i32 {
            continue;
        }
        for (col, &p) in line.iter().enumerate() {
            let qx = x + col as i32;
            if qx >= 0 && qx < c.w as i32 {
                let i = py as usize * c.w + qx as usize;
                c.px[i] = if alpha >= 1.0 { p } else { mix(c.px[i], p, alpha.max(0.0)) };
            }
        }
    }
}

/// A wooden signpost standing on the ground at `x` (the text is drawn over it at the screen's resolution).
fn post(c: &mut Canvas, x: f32, ground: f32) {
    let (x, g) = (x.round() as i32, ground.round() as i32);
    fill(c, x - 1, g - 22, x + 1, g, |_, _| 0xFF6A4424);
    fill(c, x - 15, g - 36, x + 15, g - 20, |_, _| 0xFF2A1A0A);
    fill(c, x - 14, g - 35, x + 14, g - 21, |px, py| scale(0xFFD8A868, 0.92 + noise(px / 3, py, 51) * 0.12));
}

fn object(c: &mut Canvas, o: &ObjDraw, (cx, cy): (f32, f32), s: &Scene) {
    let a = art::art();
    let (tex, scale_by) = match o.pic {
        Pic::File(i) => (&super::sprites::sprites()[i as usize], 1.0),
        Pic::Critter(_) => (&a.critter, crate::theme::plat::CRITTER_SCALE),
        Pic::Door | Pic::Gate | Pic::Portal | Pic::Loop => return,
    };
    let (w, h) = (tex.w as f32 * scale_by, tex.h as f32 * scale_by);
    let (x, y) = (o.x - cx - w / 2.0, o.y - cy - h);
    if x + w < -8.0 || x > c.w as f32 + 8.0 {
        return;
    }
    super::bells::paint(c, o, (cx, cy));
    let mut ink = Ink::new(s.accent);
    ink.alpha = o.alpha * if o.look & HIDDEN != 0 { 0.6 } else { 1.0 };
    if let Pic::Critter(color) = o.pic {
        ink.critter = color;
    }
    if o.look & AT != 0 {
        let outline = Ink { solid: Some(s.accent), ..ink };
        for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
            blit(c, tex, x + dx, y + dy, scale_by, outline);
        }
    }
    ink.weathered = o.look & OLD != 0;
    if o.look & STACK != 0 {
        let back = Ink { alpha: ink.alpha * 0.75, ..ink };
        for k in [2.0, 1.0] {
            let off = k * crate::theme::plat::STACK_OFFSET;
            blit(c, tex, x - off, y - off, scale_by, Ink { weathered: true, ..back });
        }
    }
    blit(c, tex, x, y, scale_by, ink);
    if let Some(thumb) = s.thumbs.get(&o.item).filter(|_| matches!(o.pic, Pic::File(_))) {
        let (l, t, w, _) = super::sprites::CANVAS;
        paste(c, thumb, w, ((x + l as f32).round() as i32, (y + t as f32).round() as i32), ink.alpha);
    }
    if o.look & RECENT != 0 {
        for k in 0..3u32 {
            let seed = o.seed.wrapping_add(k * 7919);
            let sx = x + noise(seed as usize, 1, 61) * w;
            let sy = y - 2.0 + noise(seed as usize, 2, 61) * h * 0.6;
            let phase = ((s.time * 2.5 + noise(seed as usize, 3, 61) * 3.0) as u32) % 3;
            sparkle(c, sx, sy, phase);
        }
    }
    if o.look & TAGGED != 0 {
        flag(c, x + w + 1.0, o.y - cy, h.max(16.0), s.accent, s.time);
    }
}

/// A four-pointed sparkle, small, large or off.
fn sparkle(c: &mut Canvas, x: f32, y: f32, phase: u32) {
    let (x, y) = (x.round() as i32, y.round() as i32);
    let arm = match phase {
        0 => 1,
        1 => 2,
        _ => return,
    };
    for d in -arm..=arm {
        put(c, x + d, y, if d == 0 { 0xFFFFFFFF } else { 0xFFFFF0A0 });
        put(c, x, y + d, if d == 0 { 0xFFFFFFFF } else { 0xFFFFF0A0 });
    }
}

pub(super) fn put(c: &mut Canvas, x: i32, y: i32, p: u32) {
    if x >= 0 && y >= 0 && (x as usize) < c.w && (y as usize) < c.h {
        c.px[y as usize * c.w + x as usize] = p;
    }
}

/// The tag flag: a pole beside the object with a small flag in the accent color.
fn flag(c: &mut Canvas, x: f32, floor: f32, height: f32, accent: u32, time: f32) {
    let (x, top, bottom) = (x.round() as i32, (floor - height - 6.0).round() as i32, floor.round() as i32);
    fill(c, x, top, x + 1, bottom, |_, _| 0xFF2A2A30);
    let wave = ((time * 4.0) as i32) & 1;
    for r in 0..5 {
        let len = 7 - (r - 2i32).abs() + if r % 2 == wave { 0 } else { -1 };
        fill(c, x + 1, top + r, x + 1 + len, top + r + 1, |_, _| accent);
    }
}

fn player(c: &mut Canvas, s: &Scene, (cx, cy): (f32, f32)) {
    let a = art::art();
    let tex = &a.frames[s.frame.min(a.frames.len() - 1)];
    let (x, y) = ((s.player.0 - cx - 8.0).round(), (s.player.1 - cy - 16.0).round());
    let mut ink = Ink::new(s.accent);
    ink.flip = s.facing < 0.0;
    if s.carrying {
        let px = if ink.flip { x + 12.0 } else { x - 1.0 };
        blit(c, &a.pack, px, y + 6.0, 1.0, ink);
    }
    blit(c, tex, x, y, 1.0, ink);
}

/// Darkens everything outside a circle around `(x, y)` that is `k` of the way open.
fn iris(c: &mut Canvas, (x, y): (f32, f32), k: f32) {
    let r = k.clamp(0.0, 1.0) * ((c.w * c.w + c.h * c.h) as f32).sqrt();
    let r2 = r * r;
    for py in 0..c.h {
        for px in 0..c.w {
            let (dx, dy) = (px as f32 - x, py as f32 - y);
            if dx * dx + dy * dy > r2 {
                c.px[py * c.w + px] = 0xFF000000;
            }
        }
    }
}
