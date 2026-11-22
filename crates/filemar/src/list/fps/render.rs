//! The world drawn into a small image on the CPU, one ray per column like the games of the time: ceiling and floor
//! row by row, the walls and doors column by column (a door's opening as high as its folder is large, the wall
//! above it as lintel), then the file sprites from far to near behind the walls' depth, the tag markers and the
//! held weapon with its flash and the beam. Light falls off with distance in a few steps. What the crosshair is on comes out of the
//! same pass. Nothing here allocates once the buffers have their size.

use super::art::{self, ACCENT_KEY, Art, DoorKind, Tex};
use crate::theme::fps as tf;
use filemar_core::fps::ray::{self, Side};
use filemar_core::fps::room::{Cell, Room};
use filemar_core::fps::walk::Player;

/// The image and the depth of every column's wall.
#[derive(Default)]
pub(super) struct Canvas {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
    pub z: Vec<f32>,
}

impl Canvas {
    pub fn resize(&mut self, w: usize, h: usize) {
        if (self.w, self.h) != (w, h) {
            (self.w, self.h) = (w, h);
            self.px = vec![0; w * h];
            self.z = vec![0.0; w];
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

/// How a door is drawn.
#[derive(Clone, Copy)]
pub(super) struct DoorLook {
    pub kind: DoorKind,
    /// The opening's height (fraction of the wall).
    pub height: f32,
    pub tagged: bool,
    pub aimed: bool,
}

/// Looks of a file sprite.
pub(super) const TAGGED: u8 = 1;
pub(super) const AIMED: u8 = 2;
pub(super) const HIDDEN: u8 = 4;
pub(super) const RECENT: u8 = 8;
pub(super) const OLD: u8 = 16;

/// A file standing in the room (or fading out of it), as drawn this frame.
#[derive(Clone, Copy)]
pub(super) struct SpriteDraw {
    pub x: f32,
    pub y: f32,
    pub art: u8,
    /// Height (fraction of a wall).
    pub scale: f32,
    pub look: u8,
    /// 1: solid; less: fading in or out.
    pub alpha: f32,
    /// The list item (`u32::MAX`: a removed file fading).
    pub item: u32,
    pub depth: f32,
}

pub(super) struct Scene<'a> {
    pub room: &'a Room,
    pub player: Player,
    /// Horizontal field of view (radians).
    pub fov: f32,
    pub theme: usize,
    pub doors: &'a [DoorLook],
    /// Vertical offset of the view from walking (fraction of the height).
    pub bob: f32,
    /// The weapon's flash (1 just fired, 0 none), the held weapon (`None`: not drawn), the beam gun's beam (1 just
    /// fired, 0 none) and how far the crosshair picks things (cells).
    pub flash: f32,
    pub weapon: Option<usize>,
    pub beam: f32,
    pub reach: f32,
    pub accent: u32,
}

/// What the crosshair is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Aim {
    /// A sprite: its index in the frame's sprites.
    Sprite(usize),
    /// A door: its index in the room.
    Door(u16),
}

/// Camera values shared by the passes.
#[derive(Clone, Copy)]
pub(super) struct Camera {
    pub dir: (f32, f32),
    pub plane: (f32, f32),
    pub focal: f32,
    pub horizon: f32,
    pub w: f32,
}

impl Camera {
    pub fn new(p: &Player, fov: f32, w: usize, h: usize, bob: f32) -> Self {
        let dir = p.dir();
        let k = (fov / 2.0).tan();
        let w = w as f32;
        let focal = (w / 2.0) / k;
        let horizon = h as f32 / 2.0 + p.pitch * h as f32 / 2.0 + bob * h as f32;
        Camera { dir, plane: (-dir.1 * k, dir.0 * k), focal, horizon, w }
    }

    /// Screen x and depth of world point `(x, y)` seen from `p` (`None`: behind).
    pub fn project(&self, p: &Player, x: f32, y: f32) -> Option<(f32, f32)> {
        let (rx, ry) = (x - p.x, y - p.y);
        let (d, pl) = (self.dir, self.plane);
        let inv = 1.0 / (pl.0 * d.1 - d.0 * pl.1);
        let tx = inv * (d.1 * rx - d.0 * ry);
        let depth = inv * (-pl.1 * rx + pl.0 * ry);
        (depth > 0.05).then(|| (self.w / 2.0 * (1.0 + tx / depth), depth))
    }

    /// Screen y of height `z` (0 floor, 1 ceiling) at `depth`.
    pub fn y_at(&self, z: f32, depth: f32) -> f32 {
        self.horizon + (0.5 - z) * self.focal / depth
    }
}

#[inline]
fn light(dist: f32) -> f32 {
    let f = (1.0 - dist / tf::LIGHT_RANGE).max(tf::SHADE_MIN);
    (f * tf::SHADE_LEVELS).ceil() / tf::SHADE_LEVELS
}

/// Draws `scene` into `c` with `sprites` (sorted here, far to near); returns what the crosshair is on.
pub(super) fn render(c: &mut Canvas, s: &Scene, sprites: &mut [SpriteDraw]) -> Option<Aim> {
    let a = art::art();
    let cam = Camera::new(&s.player, s.fov, c.w, c.h, s.bob);
    flats(c, s, &cam, a);
    let mut aim = walls(c, s, &cam, a);
    for sp in sprites.iter_mut() {
        sp.depth = cam.project(&s.player, sp.x, sp.y).map_or(-1.0, |p| p.1);
    }
    sprites.sort_unstable_by(|x, y| y.depth.total_cmp(&x.depth));
    for (i, sp) in sprites.iter().enumerate() {
        if draw_sprite(c, &cam, s, a, sp) {
            aim = Some(Aim::Sprite(i));
        }
    }
    if let Some(weapon) = s.weapon {
        draw_weapon(c, s, a, weapon);
    }
    aim
}

/// Ceiling and floor, one row at a time.
fn flats(c: &mut Canvas, s: &Scene, cam: &Camera, a: &Art) {
    let (p, (dx, dy), (qx, qy)) = (&s.player, cam.dir, cam.plane);
    let (floor, ceiling) = (&a.floors[s.theme], &a.ceilings[s.theme]);
    let (r0x, r0y, r1x, r1y) = (dx - qx, dy - qy, dx + qx, dy + qy);
    let w = c.w;
    for y in 0..c.h {
        let row = y as f32 + 0.5 - cam.horizon;
        let (tex, off) = if row > 0.0 { (floor, row) } else { (ceiling, -row) };
        let dist = 0.5 * cam.focal / off.max(0.5);
        let f = (light(dist) * 256.0) as u32;
        // Texture coordinates in 16.16 fixed point; the texture side is a power of two, so wrapping is a mask.
        let unit = (art::TEX as f32) * 65536.0;
        let (sx, sy) = ((dist * (r1x - r0x) / w as f32 * unit) as i64, (dist * (r1y - r0y) / w as f32 * unit) as i64);
        let (mut fx, mut fy) = (((p.x + dist * r0x) * unit) as i64, ((p.y + dist * r0y) * unit) as i64);
        let mask = art::TEX as i64 - 1;
        let line = &mut c.px[y * w..(y + 1) * w];
        for px in line.iter_mut() {
            let (tx, ty) = ((fx >> 16) & mask, (fy >> 16) & mask);
            *px = art::shade(tex.px[(ty * art::TEX as i64 + tx) as usize], f);
            fx += sx;
            fy += sy;
        }
    }
}

/// The walls and doors; returns the door under the crosshair.
fn walls(c: &mut Canvas, s: &Scene, cam: &Camera, a: &Art) -> Option<Aim> {
    let (p, (dx, dy), (qx, qy)) = (&s.player, cam.dir, cam.plane);
    let (w, h) = (c.w, c.h);
    let wall = &a.walls[s.theme];
    let mut aim = None;
    for x in 0..w {
        let k = 2.0 * (x as f32 + 0.5) / w as f32 - 1.0;
        let hit = ray::cast(s.room, p.x, p.y, dx + qx * k, dy + qy * k, 64.0);
        c.z[x] = hit.dist;
        let top = cam.y_at(1.0, hit.dist);
        let bottom = cam.y_at(0.0, hit.dist);
        let mut f = light(hit.dist);
        if hit.side == Side::Y {
            f *= tf::SIDE_SHADE;
        }
        let door = match hit.cell {
            Cell::Door(d) => s.doors.get(d as usize).map(|l| (d, *l)),
            _ => None,
        };
        if x == w / 2
            && let Some((d, _)) = door
            && hit.dist <= s.reach
        {
            aim = Some(Aim::Door(d));
        }
        let (y0, y1) = (top.max(0.0) as usize, (bottom.ceil().max(0.0) as usize).min(h));
        let span = (bottom - top).max(1e-3);
        let fi = (f * 256.0) as u32;
        let tx = ((hit.u * art::TEX as f32) as usize).min(art::TEX - 1);
        for y in y0..y1 {
            let v = ((y as f32 + 0.5 - top) / span).clamp(0.0, 0.999);
            let color = match door {
                Some((_, look)) => door_texel(a, wall, look, (hit.u, v), f, s.accent),
                None => art::shade(wall.px[(v * art::TEX as f32) as usize * art::TEX + tx], fi),
            };
            c.px[y * w + x] = color;
        }
    }
    aim
}

/// A door's pixel at `(u, v)` of its wall cell: the lintel above the opening is wall.
fn door_texel(a: &Art, wall: &Tex, look: DoorLook, (u, v): (f32, f32), f: f32, accent: u32) -> u32 {
    let lintel = 1.0 - look.height;
    if v < lintel || look.kind == DoorKind::Secret {
        let c = wall.at(u, v);
        // A secret door shows only faint seams.
        let seam = look.kind == DoorKind::Secret && v >= lintel && (u < 0.06 || u > 0.94 || (v - lintel) < 0.02);
        return art::scale(c, if seam { f * 0.7 } else { f });
    }
    let dv = (v - lintel) / look.height;
    let tex = match look.kind {
        DoorKind::Folder | DoorKind::Secret => &a.door,
        DoorKind::Exit => &a.exit,
        DoorKind::Wing | DoorKind::Back => &a.arch,
        DoorKind::Portal => &a.portal,
        DoorKind::Elevator => &a.elevator,
    };
    let mut c = tex.at(u, dv);
    if look.kind == DoorKind::Wing && (u < 0.07 || u > 0.93 || dv < 0.06) {
        c = 0xFF5AA0E6;
    }
    let lit = if look.aimed { 1.25 } else { 1.0 };
    let c = art::scale(c, f * lit);
    // A tagged door gets a bright frame, so the selection reads from afar.
    if look.tagged && (u < 0.12 || u > 0.88 || dv < 0.08) { accent } else { c }
}

/// Draws one sprite; returns whether it lies under the crosshair (in front of what was found so far).
fn draw_sprite(c: &mut Canvas, cam: &Camera, s: &Scene, a: &Art, sp: &SpriteDraw) -> bool {
    if sp.depth <= 0.05 || sp.alpha <= 0.0 {
        return false;
    }
    let Some((sx, depth)) = cam.project(&s.player, sp.x, sp.y) else { return false };
    let size = cam.focal / depth * sp.scale;
    let (w, h) = (c.w as i32, c.h as i32);
    let bottom = cam.y_at(0.0, depth);
    let (left, top) = (sx - size / 2.0, bottom - size);
    let tex = &a.sprites[sp.art as usize];
    let f = if sp.look & RECENT != 0 { 1.0 } else { light(depth) };
    let (x0, x1) = ((left.floor() as i32).max(0), ((left + size).ceil() as i32).min(w));
    let (y0, y1) = ((top.floor() as i32).max(0), (bottom.ceil() as i32).min(h));
    for x in x0..x1 {
        if depth >= c.z[x as usize] {
            continue;
        }
        let u = ((x as f32 + 0.5 - left) / size).clamp(0.0, 0.999);
        for y in y0..y1 {
            if sp.look & HIDDEN != 0 && (x + y) % 2 == 0 {
                continue;
            }
            if sp.alpha < 1.0 && bayer(x, y) >= sp.alpha {
                continue;
            }
            let v = ((y as f32 + 0.5 - top) / size).clamp(0.0, 0.999);
            let t = tex.at(u, v);
            if t >> 24 == 0 {
                continue;
            }
            c.px[(y * w + x) as usize] = sprite_color(t, sp.look, f, s.accent, x, y);
        }
    }
    if sp.look & TAGGED != 0 {
        let m = (size * 0.22).max(4.0);
        draw_flat(c, &a.marker, sx - m / 2.0, top - m * 1.3, m, depth, s.accent);
    }
    // Aiming is horizontal only, like the games' vertical auto-aim: small files stand below the crosshair.
    let cx = c.w as f32 / 2.0;
    let slack = tf::AIM_SLACK;
    sp.item != u32::MAX
        && depth <= s.reach
        && depth < c.z[c.w / 2]
        && (left - slack..=left + size + slack).contains(&cx)
}

fn sprite_color(t: u32, look: u8, f: f32, accent: u32, x: i32, y: i32) -> u32 {
    let mut col = t;
    if look & OLD != 0 {
        let grey = ((t >> 16 & 0xFF) + (t >> 8 & 0xFF) + (t & 0xFF)) / 3;
        col = art::mix(col, 0xFF000000 | (grey * 0x010101), 0.6);
        if (x * 7 + y * 13) % 11 == 0 {
            col = art::mix(col, 0xFFB0A890, 0.5); // dust
        }
    }
    if look & TAGGED != 0 {
        col = art::mix(col, accent, 0.35);
    }
    let mut f = f;
    if look & RECENT != 0 {
        col = art::mix(col, 0xFFFFF0C0, 0.15);
        f *= 1.1;
    }
    if look & AIMED != 0 {
        f *= 1.3;
    }
    art::scale(col, f)
}

/// An upright flat image (the marker) at `depth`, drawn where no wall is nearer.
fn draw_flat(c: &mut Canvas, tex: &Tex, left: f32, top: f32, size: f32, depth: f32, accent: u32) {
    let (w, h) = (c.w as i32, c.h as i32);
    let (x0, x1) = ((left.floor() as i32).max(0), ((left + size).ceil() as i32).min(w));
    let (y0, y1) = ((top.floor() as i32).max(0), ((top + size).ceil() as i32).min(h));
    for x in x0..x1 {
        if depth >= c.z[x as usize] {
            continue;
        }
        let u = ((x as f32 + 0.5 - left) / size).clamp(0.0, 0.999);
        for y in y0..y1 {
            let t = tex.at(u, ((y as f32 + 0.5 - top) / size).clamp(0.0, 0.999));
            if t >> 24 != 0 {
                c.px[(y * w + x) as usize] = if t == ACCENT_KEY { accent } else { t };
            }
        }
    }
}

/// The held weapon at the bottom middle, swaying with the walk, with its flash when it fired and the beam.
fn draw_weapon(c: &mut Canvas, s: &Scene, a: &Art, weapon: usize) {
    let t = &a.weapons[weapon];
    let px = (c.h / 64).max(2);
    let (tw, th) = (t.w * px, t.h * px);
    let sway = (s.player.walked * tf::BOB_RATE * std::f32::consts::PI).sin() * s.bob.abs().min(0.02) * 400.0;
    let left = (c.w as i32 - tw as i32) / 2 + sway as i32;
    let top = c.h as i32 - th as i32 + (s.bob.abs() * c.h as f32 * 2.0) as i32;
    for ty in 0..th {
        for tx in 0..tw {
            let v = t.px[(ty / px) * t.w + tx / px];
            if v >> 24 == 0 {
                continue;
            }
            let (x, y) = (left + tx as i32, top + ty as i32);
            if x >= 0 && y >= 0 && (x as usize) < c.w && (y as usize) < c.h {
                c.px[y as usize * c.w + x as usize] = if v == ACCENT_KEY { s.accent } else { v };
            }
        }
    }
    if s.beam > 0.0 {
        draw_beam(c, left + tw as i32 / 2, top, s.beam);
    }
    if s.flash > 0.0 {
        let (cx, cy) = (left + tw as i32 / 2, top - px as i32);
        let r = (s.flash * px as f32 * 5.0) as i32;
        for y in (cy - r).max(0)..(cy + r + 1).min(c.h as i32) {
            for x in (cx - r).max(0)..(cx + r + 1).min(c.w as i32) {
                let d = (x - cx).abs() + (y - cy).abs();
                if d <= r && ((x - cx) == 0 || (y - cy) == 0 || d <= r / 2) {
                    let i = y as usize * c.w + x as usize;
                    c.px[i] = art::mix(c.px[i], 0xFFE8FFFF, s.flash);
                }
            }
        }
    }
}

/// The beam from the gun's muzzle at `(x0, y0)` to the crosshair, thinning as it fades (`k` 1..0), and a ring
/// where it hits.
fn draw_beam(c: &mut Canvas, x0: i32, y0: i32, k: f32) {
    const CORE: u32 = 0xFFE8FFFF;
    const GLOW: u32 = 0xFF47D7E8;
    let (x1, y1) = ((c.w / 2) as i32, (c.h / 2) as i32);
    let half = (k * (c.h as f32 / 60.0)).max(1.0);
    for y in y1.max(0)..y0.min(c.h as i32) {
        let t = (y - y1) as f32 / (y0 - y1).max(1) as f32;
        let mid = x1 as f32 + (x0 - x1) as f32 * t;
        let r = half * (0.4 + 0.6 * t);
        for x in ((mid - r - 1.0) as i32).max(0)..((mid + r + 2.0) as i32).min(c.w as i32) {
            let d = (x as f32 + 0.5 - mid).abs();
            if d > r + 1.0 || bayer(x, y) >= k {
                continue;
            }
            let i = y as usize * c.w + x as usize;
            c.px[i] = if d <= r * 0.45 { CORE } else { art::mix(c.px[i], GLOW, 0.75) };
        }
    }
    let ring = ((1.0 - k) * c.h as f32 / 8.0 + 2.0) as i32;
    for a in 0..64 {
        let ang = a as f32 / 64.0 * std::f32::consts::TAU;
        let (x, y) = (x1 + (ang.cos() * ring as f32) as i32, y1 + (ang.sin() * ring as f32 * 0.6) as i32);
        if x >= 0 && y >= 0 && (x as usize) < c.w && (y as usize) < c.h {
            c.px[y as usize * c.w + x as usize] = GLOW;
        }
    }
}

/// An ordered dither threshold (0..1) for pixel `(x, y)`: fading without blending.
fn bayer(x: i32, y: i32) -> f32 {
    const M: [u8; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
    (M[((y & 3) * 4 + (x & 3)) as usize] as f32 + 0.5) / 16.0
}
