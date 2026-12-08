//! The world drawn into a small image on the CPU, one ray per column like the games of the time: [`super::world`]
//! draws the floors, steps, ceilings, walls and doors, then come the file sprites from far to near behind what is
//! nearer (a depth per pixel), the tag markers and the held weapon with its flash and the beam. Light falls off with
//! distance in a few steps. What the crosshair is on comes out of the same pass. Nothing here allocates once the
//! buffers have their size.

use super::art::{self, ACCENT_KEY, Art, DoorKind, RoomTheme, Tex};
use crate::model::{Player, Room, Weapon};
use crate::theme as tf;
use filemar_fs::listing::ItemIx;
use filemar_fs::tree::FileClass;
use filemar_view::explore::pixel_canvas::PixelCanvas;
use filemar_view::file_age::FileAge;

/// The image, the depth of every column's wall and the depth of every pixel.
#[derive(Default)]
pub(super) struct Canvas {
    pub(crate) image: PixelCanvas,
    pub(crate) z: Vec<f32>,
    pub(crate) zb: Vec<f32>,
}

impl Canvas {
    pub(crate) fn resize(&mut self, w: usize, h: usize) {
        if self.image.resize(w, h) {
            self.z = vec![0.0; w];
            self.zb = vec![0.0; w * h];
        }
    }
}

/// How a door is drawn.
#[derive(Clone, Copy)]
pub(super) struct DoorLook {
    pub(crate) kind: DoorKind,
    /// The opening's height (fraction of the wall).
    pub(crate) height: f32,
    pub(crate) tagged: bool,
    pub(crate) aimed: bool,
}

/// How a file sprite looks besides its class.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct SpriteLook {
    /// Selected: tinted with the accent, a marker over it.
    pub(crate) tagged: bool,
    /// Under the crosshair: brighter.
    pub(crate) aimed: bool,
    /// A hidden file: every second pixel see-through.
    pub(crate) hidden: bool,
    /// Recently changed files glow, old ones are grey and dusty.
    pub(crate) age: FileAge,
}

/// A file standing in the room (or fading out of it), as drawn this frame.
#[derive(Clone, Copy)]
pub(super) struct SpriteDraw {
    pub(crate) x: f32,
    pub(crate) y: f32,
    /// The floor it stands on.
    pub(crate) z: f32,
    pub(crate) class: FileClass,
    /// Height (fraction of a wall).
    pub(crate) scale: f32,
    pub(crate) look: SpriteLook,
    /// 1: solid; less: fading in or out.
    pub(crate) alpha: f32,
    /// The list item (`None`: a removed file fading).
    pub(crate) item: Option<ItemIx>,
    pub(crate) depth: f32,
}

pub(super) struct Scene<'a> {
    pub(crate) room: &'a Room,
    pub(crate) player: Player,
    /// Horizontal field of view (radians).
    pub(crate) fov: f32,
    pub(crate) theme: RoomTheme,
    /// How far the light reaches (cells).
    pub(crate) light: f32,
    pub(crate) doors: &'a [DoorLook],
    /// Vertical offset of the view from walking (fraction of the height).
    pub(crate) bob: f32,
    /// The weapon's flash (1 just fired, 0 none), the held weapon (`None`: not drawn), the beam gun's beam (1 just
    /// fired, 0 none) and how far the crosshair picks things (cells).
    pub(crate) flash: f32,
    pub(crate) weapon: Option<Weapon>,
    pub(crate) beam: f32,
    pub(crate) reach: f32,
    pub(crate) accent: u32,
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
    pub(crate) dir: (f32, f32),
    pub(crate) plane: (f32, f32),
    pub(crate) focal: f32,
    pub(crate) horizon: f32,
    pub(crate) w: f32,
    /// The eye's height.
    pub(crate) eye: f32,
    /// How far the light reaches (cells).
    pub(crate) range: f32,
}

impl Camera {
    pub(crate) fn new(p: &Player, fov: f32, w: usize, h: usize, bob: f32) -> Self {
        let dir = p.dir();
        let k = (fov / 2.0).tan();
        let w = w as f32;
        let focal = (w / 2.0) / k;
        let horizon = h as f32 / 2.0 + p.pitch() * h as f32 / 2.0 + bob * h as f32;
        Camera { dir, plane: (-dir.1 * k, dir.0 * k), focal, horizon, w, eye: p.eye(), range: tf::LIGHT_RANGE }
    }

    /// Screen x and depth of world point `(x, y)` seen from `p` (`None`: behind).
    pub(crate) fn project(&self, p: &Player, x: f32, y: f32) -> Option<(f32, f32)> {
        let (rx, ry) = (x - p.x(), y - p.y());
        let (d, pl) = (self.dir, self.plane);
        let inv = 1.0 / (pl.0 * d.1 - d.0 * pl.1);
        let tx = inv * (d.1 * rx - d.0 * ry);
        let depth = inv * (-pl.1 * rx + pl.0 * ry);
        (depth > 0.05).then(|| (self.w / 2.0 * (1.0 + tx / depth), depth))
    }

    /// Screen y of height `z` at `depth`.
    pub(crate) fn y_at(&self, z: f32, depth: f32) -> f32 {
        self.horizon + (self.eye - z) * self.focal / depth
    }
}

impl Camera {
    /// The light at `dist`: full near the player, falling off in a few steps.
    #[inline]
    pub(crate) fn light(&self, dist: f32) -> f32 {
        let f = (1.0 - dist / self.range).max(tf::SHADE_MIN);
        (f * tf::SHADE_LEVELS).ceil() / tf::SHADE_LEVELS
    }
}

/// Draws `scene` into `c` with `sprites` (sorted here, far to near); returns what the crosshair is on.
pub(super) fn render(c: &mut Canvas, s: &Scene, sprites: &mut [SpriteDraw]) -> Option<Aim> {
    let a = art::art();
    let mut cam = Camera::new(&s.player, s.fov, c.image.w, c.image.h, s.bob);
    cam.range = s.light;
    let mut aim = super::world::world(c, s, &cam, a);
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

/// Draws one sprite; returns whether it lies under the crosshair (in front of what was found so far).
fn draw_sprite(c: &mut Canvas, cam: &Camera, s: &Scene, a: &Art, sp: &SpriteDraw) -> bool {
    if sp.depth <= 0.05 || sp.alpha <= 0.0 {
        return false;
    }
    let Some((sx, depth)) = cam.project(&s.player, sp.x, sp.y) else { return false };
    let size = cam.focal / depth * sp.scale;
    let (w, h) = (c.image.w as i32, c.image.h as i32);
    let bottom = cam.y_at(sp.z, depth);
    let (left, top) = (sx - size / 2.0, bottom - size);
    let tex = a.sprite(sp.class);
    let f = if sp.look.age == FileAge::Recent { 1.0 } else { cam.light(depth) };
    let (x0, x1) = ((left.floor() as i32).max(0), ((left + size).ceil() as i32).min(w));
    let (y0, y1) = ((top.floor() as i32).max(0), (bottom.ceil() as i32).min(h));
    for x in x0..x1 {
        let u = ((x as f32 + 0.5 - left) / size).clamp(0.0, 0.999);
        for y in y0..y1 {
            if depth >= c.zb[(y * w + x) as usize] || (sp.look.hidden && (x + y) % 2 == 0) {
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
            c.image.px[(y * w + x) as usize] = sprite_color(t, sp.look, f, s.accent, x, y);
        }
    }
    if sp.look.tagged {
        let m = (size * 0.22).max(4.0);
        draw_flat(c, &a.marker, sx - m / 2.0, top - m * 1.3, m, depth, s.accent);
    }
    // Aiming is horizontal only, like the games' vertical auto-aim: small files stand below the crosshair.
    let cx = c.image.w as f32 / 2.0;
    let slack = tf::AIM_SLACK;
    sp.item.is_some()
        && depth <= s.reach
        && depth < c.z[c.image.w / 2]
        && (left - slack..=left + size + slack).contains(&cx)
}

fn sprite_color(t: u32, look: SpriteLook, f: f32, accent: u32, x: i32, y: i32) -> u32 {
    let mut col = t;
    if look.age == FileAge::Old {
        let grey = ((t >> 16 & 0xFF) + (t >> 8 & 0xFF) + (t & 0xFF)) / 3;
        col = art::mix(col, 0xFF000000 | (grey * 0x010101), 0.6);
        if (x * 7 + y * 13) % 11 == 0 {
            col = art::mix(col, 0xFFB0A890, 0.5); // dust
        }
    }
    if look.tagged {
        col = art::mix(col, accent, 0.35);
    }
    let mut f = f;
    if look.age == FileAge::Recent {
        col = art::mix(col, 0xFFFFF0C0, 0.15);
        f *= 1.1;
    }
    if look.aimed {
        f *= 1.3;
    }
    art::scale(col, f)
}

/// An upright flat image (the marker) at `depth`, drawn where no wall is nearer.
fn draw_flat(c: &mut Canvas, tex: &Tex, left: f32, top: f32, size: f32, depth: f32, accent: u32) {
    let (w, h) = (c.image.w as i32, c.image.h as i32);
    let (x0, x1) = ((left.floor() as i32).max(0), ((left + size).ceil() as i32).min(w));
    let (y0, y1) = ((top.floor() as i32).max(0), ((top + size).ceil() as i32).min(h));
    for x in x0..x1 {
        let u = ((x as f32 + 0.5 - left) / size).clamp(0.0, 0.999);
        for y in y0..y1 {
            let t = tex.at(u, ((y as f32 + 0.5 - top) / size).clamp(0.0, 0.999));
            if t >> 24 != 0 && depth < c.zb[(y * w + x) as usize] {
                c.image.px[(y * w + x) as usize] = if t == ACCENT_KEY { accent } else { t };
            }
        }
    }
}

/// The held weapon at the bottom middle, swaying with the walk, with its flash when it fired and the beam.
fn draw_weapon(c: &mut Canvas, s: &Scene, a: &Art, weapon: Weapon) {
    let t = a.held(weapon);
    let px = (c.image.h / 64).max(2);
    let (tw, th) = (t.w * px, t.h * px);
    let sway = (s.player.walked() * tf::BOB_RATE * std::f32::consts::PI).sin() * s.bob.abs().min(0.02) * 400.0;
    let left = (c.image.w as i32 - tw as i32) / 2 + sway as i32;
    let top = c.image.h as i32 - th as i32 + (s.bob.abs() * c.image.h as f32 * 2.0) as i32;
    for ty in 0..th {
        for tx in 0..tw {
            let v = t.px[(ty / px) * t.w + tx / px];
            if v >> 24 == 0 {
                continue;
            }
            let (x, y) = (left + tx as i32, top + ty as i32);
            if x >= 0 && y >= 0 && (x as usize) < c.image.w && (y as usize) < c.image.h {
                c.image.px[y as usize * c.image.w + x as usize] = if v == ACCENT_KEY { s.accent } else { v };
            }
        }
    }
    if s.beam > 0.0 {
        draw_beam(c, left + tw as i32 / 2, top, s.beam);
    }
    if s.flash > 0.0 {
        let (cx, cy) = (left + tw as i32 / 2, top - px as i32);
        let r = (s.flash * px as f32 * 5.0) as i32;
        for y in (cy - r).max(0)..(cy + r + 1).min(c.image.h as i32) {
            for x in (cx - r).max(0)..(cx + r + 1).min(c.image.w as i32) {
                let d = (x - cx).abs() + (y - cy).abs();
                if d <= r && ((x - cx) == 0 || (y - cy) == 0 || d <= r / 2) {
                    let i = y as usize * c.image.w + x as usize;
                    c.image.px[i] = art::mix(c.image.px[i], 0xFFE8FFFF, s.flash);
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
    let (x1, y1) = ((c.image.w / 2) as i32, (c.image.h / 2) as i32);
    let half = (k * (c.image.h as f32 / 60.0)).max(1.0);
    for y in y1.max(0)..y0.min(c.image.h as i32) {
        let t = (y - y1) as f32 / (y0 - y1).max(1) as f32;
        let mid = x1 as f32 + (x0 - x1) as f32 * t;
        let r = half * (0.4 + 0.6 * t);
        for x in ((mid - r - 1.0) as i32).max(0)..((mid + r + 2.0) as i32).min(c.image.w as i32) {
            let d = (x as f32 + 0.5 - mid).abs();
            if d > r + 1.0 || bayer(x, y) >= k {
                continue;
            }
            let i = y as usize * c.image.w + x as usize;
            c.image.px[i] = if d <= r * 0.45 { CORE } else { art::mix(c.image.px[i], GLOW, 0.75) };
        }
    }
    let ring = ((1.0 - k) * c.image.h as f32 / 8.0 + 2.0) as i32;
    for a in 0..64 {
        let ang = a as f32 / 64.0 * std::f32::consts::TAU;
        let (x, y) = (x1 + (ang.cos() * ring as f32) as i32, y1 + (ang.sin() * ring as f32 * 0.6) as i32);
        if x >= 0 && y >= 0 && (x as usize) < c.image.w && (y as usize) < c.image.h {
            c.image.px[y as usize * c.image.w + x as usize] = GLOW;
        }
    }
}

/// An ordered dither threshold (0..1) for pixel `(x, y)`: fading without blending.
fn bayer(x: i32, y: i32) -> f32 {
    const M: [u8; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
    (M[((y & 3) * 4 + (x & 3)) as usize] as f32 + 0.5) / 16.0
}
