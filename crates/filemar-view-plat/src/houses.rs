//! The back row of houses (`model::house`): what each house in view shows this frame and its pixel art. A house stands
//! on the terrace behind the files (as high as the highest pedestal, so files hide little of it): walls in one color
//! (the folder's own color where the user gave it one), a gabled roof, windows on every floor (lit when something in
//! the folder changed this week), the door at the bottom (wooden, a swirling portal for links, an orange one for links
//! back up, barred when access is denied) and an outline in the accent color when it is the highlighted target.

use super::Stage;
use super::finds::FindMark;
use super::render::Canvas;
use crate::model::{self, HOUSE_W, HouseKind};
use crate::model::{GROUND, TERRACE, TILE_PX};
use filemar_fs::time::Timestamp;
use filemar_ui_base::color::RgbExt as _;
use filemar_ui_base::geom::{V2, v2};
use filemar_view::art::{mix, noise, scale};
use filemar_view::view_cx::ViewRead;

const T: f32 = TILE_PX as f32;
/// The house's width inside its slot, the roof's height and overhang, the door's size, a window's size (pixels).
const WIDE: i32 = 34;
const ROOF: i32 = 9;
const EAVES: i32 = 2;
const DOOR: (i32, i32) = (10, 15);
const PANE: i32 = 6;
/// Pixels per floor (a row of windows).
const STOREY: i32 = 13;

const WALL: u32 = 0xFFC8B89A;
const WALL_ALT: u32 = 0xFFB8A888;
const ROOF_TILE: u32 = 0xFF8A3A2E;
const EDGE: u32 = 0xFF2A1E16;
const LIT: u32 = 0xFFF6D46A;
const DARK: u32 = 0xFF2A3446;
const WOOD: u32 = 0xFF7A4E2A;
const BARS: u32 = 0xFF9AA0AA;

/// A house as drawn this frame (level pixels).
#[derive(Clone, Copy)]
pub(super) struct HouseDraw {
    /// The left edge of the house and its height without the roof.
    pub(crate) x: f32,
    pub(crate) h: f32,
    pub(crate) kind: HouseKind,
    pub(crate) lit: bool,
    /// Outlined in the accent color: the house in front of the character, or the one a drag would drop into.
    pub(crate) focused: bool,
    pub(crate) alpha: f32,
    /// The wall color (the folder's own color, else the row's plain one).
    pub(crate) wall: u32,
    /// The filter's search: a beam over a match, a miss fades.
    pub(crate) find: FindMark,
    /// The house's width and the top of its roof (level pixels), for the beam over a match.
    pub(crate) width: f32,
    pub(crate) top: f32,
}

impl Stage<'_> {
    /// The top right corner of house `h`'s walls, under the roof's eaves (level pixels).
    pub(crate) fn wall_corner(&self, vcx: &ViewRead<'_>, h: &model::House) -> V2 {
        let right = h.x0 * T + (HOUSE_W * T + WIDE as f32) / 2.0;
        let top = (GROUND - TERRACE - model::house_height(self.watch.count(vcx, h.item))) * T;
        v2(right, top + ROOF as f32)
    }

    /// The houses in view this frame, appended to `out`.
    pub(crate) fn house_draws(&self, vcx: &ViewRead<'_>, cam_x: f32, width: f32, out: &mut Vec<HouseDraw>) {
        out.clear();
        let now = Timestamp::now();
        for (n, (k, h)) in self.course.level.houses_by_ix().enumerate() {
            // Every second house has the other plain wall color.
            let alternate = n % 2 == 1;
            let x = h.x0 * T + (HOUSE_W * T - WIDE as f32) / 2.0;
            if x + WIDE as f32 + 4.0 < cam_x || x - 4.0 > cam_x + width {
                continue;
            }
            let newest = self.watch.newest(vcx, h.item);
            let wall = match vcx.folder_color(h.item) {
                Some(c) => c.to_pixel(),
                None if alternate => WALL_ALT,
                None => WALL,
            };
            out.push(HouseDraw {
                x,
                h: model::house_height(self.watch.count(vcx, h.item)) * T - ROOF as f32,
                kind: self.house_kind(vcx, h.item),
                lit: model::house_lit(newest, now),
                focused: (self.course.house == Some(k) && self.course.at.is_none()) || self.drop_house == Some(h.item),
                alpha: if h.hidden { 0.6 } else { 1.0 } * self.finds.mark(h.item).opacity(),
                wall,
                find: self.finds.mark(h.item),
                width: WIDE as f32,
                top: (GROUND - TERRACE - model::house_height(self.watch.count(vcx, h.item))) * T,
            });
        }
    }
}

/// Paints house `d` with the camera at `cam`; `accent` outlines the highlighted one.
pub(super) fn paint(c: &mut Canvas, d: &HouseDraw, cam: V2, accent: u32) {
    let (cx, cy) = (cam.x, cam.y);
    let left = (d.x - cx).round() as i32;
    let ground = ((GROUND - TERRACE) * T - cy).round() as i32;
    let body = d.h.round() as i32;
    let top = ground - body - ROOF;
    for y in (top - 1).max(0)..ground.min(c.h as i32) {
        for x in (left - EAVES - 1).max(0)..(left + WIDE + EAVES + 1).min(c.w as i32) {
            let (dx, dy) = (x - left, y - top);
            let p = match pixel(d, dx, dy, body) {
                Some(p) => p,
                None if d.focused && near_silhouette(dx, dy, body) => accent,
                None => continue,
            };
            let i = y as usize * c.w + x as usize;
            c.px[i] = if d.alpha >= 1.0 { p } else { mix(c.px[i], p, d.alpha) };
        }
    }
}

/// Whether `(dx, dy)` lies in the house's shape: the roof (a gable over the eaves) or the walls below it.
fn inside(dx: i32, dy: i32, body: i32) -> bool {
    if dy < 0 || dy >= ROOF + body {
        return false;
    }
    if dy < ROOF {
        let half = (WIDE / 2 + EAVES) * (dy + 1) / ROOF;
        return (dx - WIDE / 2).abs() <= half;
    }
    (0..WIDE).contains(&dx)
}

fn near_silhouette(dx: i32, dy: i32, body: i32) -> bool {
    [(-1, 0), (1, 0), (0, -1), (0, 1)].iter().any(|&(ox, oy)| inside(dx + ox, dy + oy, body))
}

/// The color of the house at `(dx, dy)` (from the top left of its roof), `None` outside it.
fn pixel(d: &HouseDraw, dx: i32, dy: i32, body: i32) -> Option<u32> {
    if !inside(dx, dy, body) {
        return None;
    }
    if dy < ROOF {
        let edge = !inside(dx - 1, dy, body) || !inside(dx + 1, dy, body) || dy == 0;
        let course = if dy % 3 == 2 { 0.75 } else { 0.95 + noise(dx as usize / 3, dy as usize, 71) * 0.1 };
        return Some(if edge { EDGE } else { scale(ROOF_TILE, course) });
    }
    let (wx, wy) = (dx, dy - ROOF);
    if wx == 0 || wx == WIDE - 1 || wy == body - 1 {
        return Some(EDGE);
    }
    let door_x = WIDE / 2 - DOOR.0 / 2;
    let door_y = body - DOOR.1;
    if (door_x..door_x + DOOR.0).contains(&wx) && wy >= door_y {
        return Some(door(d.kind, wx - door_x, wy - door_y));
    }
    if let Some(p) = window(d.lit, wx, wy, body) {
        return Some(p);
    }
    let brick = if (wy % 4 == 0) || ((wx + (wy / 4 % 2) * 3) % 6 == 0) { 0.86 } else { 1.0 };
    Some(scale(d.wall, brick * (0.95 + noise(wx as usize, wy as usize, 73) * 0.08)))
}

/// A window pane at `(wx, wy)` of the walls: two per floor (the ground floor's beside the door), floors counted
/// from the ground up so the windows line up whatever the height, only whole windows.
fn window(lit: bool, wx: i32, wy: i32, body: i32) -> Option<u32> {
    let col = if (4..4 + PANE).contains(&wx) {
        wx - 4
    } else if (WIDE - 4 - PANE..WIDE - 4).contains(&wx) {
        wx - (WIDE - 4 - PANE)
    } else {
        return None;
    };
    let from_ground = body - 1 - wy;
    let (floor, r) = (from_ground / STOREY, from_ground % STOREY);
    let sill = 4;
    let top = floor * STOREY + sill + PANE - 1;
    if !(sill..sill + PANE).contains(&r) || body - 1 - top < 2 {
        return None;
    }
    let row = sill + PANE - 1 - r;
    let frame = col == 0 || col == PANE - 1 || row == 0 || row == PANE - 1;
    Some(match (frame, lit) {
        (true, _) => EDGE,
        (false, true) if col + row < 5 => scale(LIT, 1.12),
        (false, true) => LIT,
        (false, false) => DARK,
    })
}

/// The door's pixel at `(x, y)` from its top left: an arch of wood, a portal's swirl, or barred.
fn door(kind: HouseKind, x: i32, y: i32) -> u32 {
    let (w, _) = DOOR;
    let arch = y < 3 && ((x - w / 2) * (x - w / 2) + (3 - y) * (3 - y) * 4) > (w / 2) * (w / 2);
    if arch {
        return EDGE;
    }
    let swirl = |dark: u32, light: u32| {
        let (dx, dy) = (x as f32 - 4.5, y as f32 - 8.0);
        let s = ((dx * dx + dy * dy).sqrt() * 0.9 + dy.atan2(dx) * 2.0).sin() * 0.5 + 0.5;
        mix(dark, light, s)
    };
    match kind {
        HouseKind::Portal => swirl(0xFF2A1440, 0xFFC890FF),
        HouseKind::Loop => swirl(0xFF40200A, 0xFFFFB050),
        HouseKind::Gate if x % 3 == 1 || y == 6 => BARS,
        HouseKind::Gate => 0xFF121418,
        HouseKind::Door if x == w - 3 && y == 9 => 0xFFD8C060,
        HouseKind::Door => {
            scale(WOOD, if x % 3 == 0 { 0.7 } else { 0.9 + noise(x as usize, y as usize / 3, 75) * 0.15 })
        }
    }
}
