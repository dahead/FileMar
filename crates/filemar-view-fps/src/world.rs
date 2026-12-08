//! The world pass: one ray per screen column marches through the room's cells, near to far, and fills the column
//! between an upper and a lower edge that close in as it goes (like the height-map engines of the time). In every
//! cell it draws the floor up to the cell's far edge when the floor lies below the eye and the ceiling when it lies
//! above; at a step up the step's face, under a lower ceiling the face above; at a wall or door the rest of the
//! column. Floors and ceilings are textured per pixel from the point they show, walls by the height they show, so
//! textures repeat on taller walls. Every pixel gets its depth for the sprites.

use super::art::{self, Art, DoorKind, Tex};
use super::render::{Camera, Canvas, DoorLook, Scene};
use crate::model::{Cell, DoorIx};
use crate::model::{March, Side};
use crate::theme as tf;

/// How far a ray goes at most (cells).
const MAX_DIST: f32 = 64.0;
/// A step's face is a little darker than the walls, so stairs read.
const STEP_SHADE: f32 = 0.85;

/// The rows whose middles lie in `a..b` (screen y), within `0..h`.
#[inline]
fn rows(a: f32, b: f32, h: usize) -> std::ops::Range<usize> {
    let start = (a - 0.5).ceil().max(0.0) as usize;
    let end = ((b - 0.5).ceil().max(0.0) as usize).min(h);
    start..end.max(start)
}

/// The texel of a horizontal surface at world point `(x, y)`.
#[inline]
fn flat_texel(tex: &Tex, x: f32, y: f32) -> u32 {
    let mask = art::TEX as i32 - 1;
    let (tx, ty) = ((x * art::TEX as f32) as i32 & mask, (y * art::TEX as f32) as i32 & mask);
    tex.px[(ty * art::TEX as i32 + tx) as usize]
}

/// The texture row of height `z` on a wall (whole wall heights repeat the texture).
#[inline]
fn wall_v(z: f32) -> f32 {
    (1.0 - z.rem_euclid(1.0)).clamp(0.0, 0.999)
}

/// Draws the world into `c`; returns the door under the crosshair.
pub(super) fn world(c: &mut Canvas, s: &Scene, cam: &Camera, a: &Art) -> Option<DoorIx> {
    let (p, (dx, dy), (qx, qy)) = (&s.player, cam.dir, cam.plane);
    let (w, h) = (c.image.w, c.image.h);
    let art::Surfaces { wall, floor: floor_tex, ceiling: ceiling_tex } = a.surfaces(s.theme);
    let room = s.room;
    let eye = cam.eye;
    let mut aim = None;
    for x in 0..w {
        let k = 2.0 * (x as f32 + 0.5) / w as f32 - 1.0;
        let (rx, ry) = (dx + qx * k, dy + qy * k);
        let (mut top, mut bottom) = (0.0f32, h as f32);
        let (mut fz, mut cz) = {
            let (px, py) = (p.x().floor() as i32, p.y().floor() as i32);
            (room.floor_at(px, py), room.ceiling_at(px, py))
        };
        c.z[x] = MAX_DIST;
        let column = Column { x, w, h, rx, ry, px: p.x(), py: p.y() };
        for at in March::new(p.x(), p.y(), rx, ry) {
            let d = at.dist;
            if fz < eye {
                let y = cam.y_at(fz, d).max(top);
                if y < bottom {
                    column.flat(c, cam, floor_tex, eye - fz, y, bottom);
                    bottom = y;
                }
            }
            if cz > eye {
                let y = cam.y_at(cz, d).min(bottom);
                if y > top {
                    column.flat(c, cam, ceiling_tex, eye - cz, top, y);
                    top = y;
                }
            }
            let mut f = cam.light(d);
            if at.side == Side::Y {
                f *= tf::SIDE_SHADE;
            }
            if top >= bottom || d > MAX_DIST {
                // Beyond the farthest ray the rest of the column is far wall.
                column.face(c, cam, wall, at.u, d, f, top, bottom);
                c.z[x] = d;
                break;
            }
            match room.cell(at.x, at.y) {
                Cell::Floor => {
                    let (nf, nc) = (room.floor_at(at.x, at.y), room.ceiling_at(at.x, at.y));
                    if nf > fz {
                        let y = cam.y_at(nf, d).max(top);
                        if y < bottom {
                            column.face(c, cam, wall, at.u, d, f * STEP_SHADE, y, bottom);
                            bottom = y;
                        }
                    }
                    if nc < cz {
                        let y = cam.y_at(nc, d).min(bottom);
                        if y > top {
                            column.face(c, cam, wall, at.u, d, f, top, y);
                            top = y;
                        }
                    }
                    (fz, cz) = (nf, nc);
                    if top >= bottom {
                        c.z[x] = d;
                        break;
                    }
                }
                Cell::Wall => {
                    column.face(c, cam, wall, at.u, d, f, top, bottom);
                    c.z[x] = d;
                    break;
                }
                Cell::Door(i) => {
                    // A door without its look (a room rebuilt since the looks were made) is drawn as wall.
                    let Some((look, door)) = s.doors.get(i.slot()).zip(room.door(i)) else {
                        column.face(c, cam, wall, at.u, d, f, top, bottom);
                        c.z[x] = d;
                        break;
                    };
                    let (look, base) = (*look, door.z);
                    for y in rows(top, bottom, h) {
                        let z = eye - (y as f32 + 0.5 - cam.horizon) * d / cam.focal;
                        let idx = y * w + x;
                        c.image.px[idx] = door_texel(a, wall, look, at.u, z - base, f, s.accent);
                        c.zb[idx] = d;
                    }
                    if x == w / 2 && d <= s.reach {
                        aim = Some(i);
                    }
                    c.z[x] = d;
                    break;
                }
            }
        }
    }
    aim
}

/// One screen column's ray.
struct Column {
    x: usize,
    w: usize,
    h: usize,
    rx: f32,
    ry: f32,
    px: f32,
    py: f32,
}

impl Column {
    /// A floor (`above` > 0: the eye is that far above it) or a ceiling (`above` < 0) between screen rows `a..b`.
    #[inline]
    fn flat(&self, c: &mut Canvas, cam: &Camera, tex: &Tex, above: f32, a: f32, b: f32) {
        let k = above * cam.focal;
        for y in rows(a, b, self.h) {
            let t = (k / (y as f32 + 0.5 - cam.horizon)).abs().max(1e-3);
            let f = (cam.light(t) * 256.0) as u32;
            let i = y * self.w + self.x;
            c.image.px[i] = art::shade(flat_texel(tex, self.px + self.rx * t, self.py + self.ry * t), f);
            c.zb[i] = t;
        }
    }

    /// An upright face (a wall, a step's face, the face under a lower ceiling) at distance `d` between rows `a..b`.
    #[expect(clippy::too_many_arguments, reason = "a face needs its column, texture, place, light and rows")]
    #[inline]
    fn face(&self, c: &mut Canvas, cam: &Camera, tex: &Tex, u: f32, d: f32, f: f32, a: f32, b: f32) {
        let fi = (f * 256.0) as u32;
        let tx = ((u * art::TEX as f32) as usize).min(art::TEX - 1);
        for y in rows(a, b, self.h) {
            let z = cam.eye - (y as f32 + 0.5 - cam.horizon) * d / cam.focal;
            let i = y * self.w + self.x;
            c.image.px[i] = art::shade(tex.px[(wall_v(z) * art::TEX as f32) as usize * art::TEX + tx], fi);
            c.zb[i] = d;
        }
    }
}

/// A door's pixel at `u` across and `z` over the floor in front of it: the opening as high as the look says, wall
/// around it.
fn door_texel(a: &Art, wall: &Tex, look: DoorLook, u: f32, z: f32, f: f32, accent: u32) -> u32 {
    let inside = (0.0..look.height).contains(&z);
    if !inside || look.kind == DoorKind::Secret {
        let c = wall.at(u, wall_v(z));
        // A secret door shows only faint seams.
        let dv = (look.height - z) / look.height;
        let seam = look.kind == DoorKind::Secret && inside && (u < 0.06 || u > 0.94 || dv < 0.02);
        return art::scale(c, if seam { f * 0.7 } else { f });
    }
    let f = f.max(tf::DOOR_LIGHT);
    let dv = ((look.height - z) / look.height).clamp(0.0, 0.999);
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
