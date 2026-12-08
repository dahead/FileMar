//! How a room is laid out, from the south (where the player comes in) to the north, every part a little deeper, so
//! going into a folder always goes down:
//!
//! - the **landing** at height 0 with the way out (the exit to the parent folder, or back to the hall in a wing) in
//!   the middle of the south wall and the spawn point in front of it, looking north;
//! - a step down into the **hall**: an aisle three cells wide runs straight through it, the files stand left and
//!   right of it on terraces that rise away from the aisle (so the rows behind show over the front ones), sorted
//!   into zones by kind of file (the largest zone first, each in the view's order), a sign at the aisle where each
//!   zone begins;
//! - another step down into the **gallery** with a lower ceiling, whose walls hold the subfolders' doors in the
//!   view's order from left to right as seen coming in: along the left wall to the far end, across the far wall,
//!   back along the right wall. More doors make the gallery longer.
//!
//! A room without subfolders has no gallery, one without files a short hall. Its [`Style`] varies the heights and
//! adds pillars, so rooms differ from folder to folder.

use super::room::{Cell, CellPos, Door, Facing, Opening, Pose, Room, Sign, Spot};
use filemar_fs::listing::ItemIx;
use filemar_fs::tree::FileClass;

/// One step of the stairs, the hall's and the gallery's floor below the landing.
const STEP: f32 = 0.25;
const HALL: f32 = -0.5;
const GALLERY: f32 = -1.0;
/// The most file columns on each side of the aisle.
const COLUMNS_MAX: i32 = 4;
/// The fewest rows of the gallery.
const GALLERY_MIN: i32 = 3;
/// How high a zone's sign hangs over the floor.
const SIGN_Z: f32 = 0.85;

/// How a room looks besides what it holds, so rooms differ: the same folder always gets the same style.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Style {
    /// The ceiling over the landing, the stairs and the hall (a hall with more files is taller).
    pub ceiling: f32,
    /// The rise of each terrace.
    pub terrace: f32,
    /// The gallery's ceiling over its floor.
    pub vault: f32,
    /// Pillars stand along the gallery's walls between the doors.
    pub pillars: bool,
}

impl Style {
    /// The style of a room with `files` files whose folder gives `seed` (a hash of its path).
    pub(crate) fn new(seed: u64, files: usize) -> Style {
        let pick = |shift: u32, n: u64| ((seed >> shift) % n) as usize;
        Style {
            ceiling: (1.2 + 0.3 * ((files as f32) + 1.0).log10()).min(2.0),
            terrace: [0.1, 0.15, 0.2][pick(0, 3)],
            vault: [1.2, 1.5, 2.2][pick(8, 3)],
            pillars: pick(16, 2) == 0,
        }
    }

    /// Lays out a room in this style with the way out `out`, the other doors `doors` and the files `files` (item and zone, in the
    /// view's order) `keep` places the files of an earlier room of the same size on their old
    /// spots where they are still in their zone (live changes), the others on the zone's free spots.
    pub(crate) fn lay_out(
        self,
        out: Opening,
        doors: &[Opening],
        files: &[(ItemIx, FileClass)],
        keep: Option<&Room>,
    ) -> Room {
        let style = self;
        let order = zone_order(files);
        let n = files.len() as i32;
        let k = ((n as f32 / 8.0).sqrt().ceil() as i32).clamp(1, COLUMNS_MAX);
        let rows = ((n + 2 * k - 1) / (2 * k)).max(1);
        let w = 4 * k + 5;
        let cx = w / 2;
        let north = (w - 3) / 2;
        let mut g = 0;
        if !doors.is_empty() {
            g = GALLERY_MIN;
            while (north + 2 * ((g + 1) / 2)) < doors.len() as i32 {
                g += 2;
            }
        }
        let hall_rows = 2 * rows + 1;
        let hall_top = if g > 0 { g + 2 } else { 1 };
        let entry_step = hall_top + hall_rows;
        let landing = entry_step + 1;
        let h = landing + 3;
        let mut room = Room::new(w, h, style.ceiling, cx as f32 + 0.5);
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let at = CellPos { x, y };
                room.set(at, Cell::Floor);
                let (floor, ceiling) = if y <= g {
                    (GALLERY, GALLERY + style.vault)
                } else if g > 0 && y == g + 1 {
                    (GALLERY + STEP, style.ceiling)
                } else if y < entry_step {
                    (HALL + style.terrace * ((x - cx).abs() / 2) as f32, style.ceiling)
                } else if y == entry_step {
                    (-STEP, style.ceiling)
                } else {
                    (0.0, style.ceiling)
                };
                room.set_heights(at, floor, ceiling);
            }
        }
        if style.pillars && g > 0 {
            // Between the door cells along the gallery's walls, one cell into the room, so no door is blocked.
            for y in (1..=g).filter(|y| (g - y) % 2 == 1) {
                room.set(CellPos { x: 1, y }, Cell::Wall);
                room.set(CellPos { x: w - 2, y }, Cell::Wall);
            }
            for x in (3..w - 3).step_by(2) {
                room.set(CellPos { x, y: 1 }, Cell::Wall);
            }
        }
        room.add_door(Door { at: CellPos { x: cx, y: h - 1 }, facing: Facing::North, z: 0.0, opening: out });
        for (&(at, facing), &opening) in gallery_slots(w, g, doors.len()).iter().zip(doors) {
            room.add_door(Door { at, facing, z: GALLERY, opening });
        }
        room.set_spawn(Pose { x: cx as f32 + 0.5, y: (h - 2) as f32 + 0.5, angle: Facing::North.angle() });
        let slots = file_slots(cx, k, rows, hall_top + hall_rows - 2);
        place_files(&mut room, &order, &slots, keep.filter(|r| r.w() == w && r.h() == h));
        room
    }
}

impl Default for Style {
    fn default() -> Self {
        Style::new(0, 0)
    }
}

/// Puts the files (in zone order) on the slots, each zone on its own stretch of them, and a sign where a zone
/// begins on each side of the aisle.
fn place_files(room: &mut Room, order: &[(ItemIx, FileClass)], slots: &[CellPos], keep: Option<&Room>) {
    let mut start = 0;
    while start < order.len() {
        let zone = order[start].1;
        let end = start + order[start..].iter().take_while(|f| f.1 == zone).count();
        let stretch = &slots[start..end.min(slots.len())];
        let mut taken = vec![false; stretch.len()];
        let mut at: Vec<Option<usize>> = vec![None; end - start];
        if let Some(old) = keep {
            for (k, &(item, _)) in order[start..end].iter().enumerate() {
                let Some(s) = old.spots().iter().find(|s| s.item == item && s.zone == zone) else { continue };
                let cell = CellPos { x: s.x.floor() as i32, y: s.y.floor() as i32 };
                if let Some(i) = stretch.iter().position(|&p| p == cell).filter(|&i| !taken[i]) {
                    taken[i] = true;
                    at[k] = Some(i);
                }
            }
        }
        let mut free = (0..stretch.len()).filter(|&i| !taken[i]);
        let count = (end - start) as u32;
        let mut side = 0;
        for (k, &(item, _)) in order[start..end].iter().enumerate() {
            let Some(i) = at[k].or_else(|| free.next()) else { continue };
            let CellPos { x, y } = stretch[i];
            room.add_spot(Spot { item, x: x as f32 + 0.5, y: y as f32 + 0.5, zone });
        }
        // The signs go where the zone's stretch begins and where it crosses to the other side.
        for &CellPos { x, y } in stretch {
            let s = (x - room.aisle() as i32).signum();
            if s != side {
                side = s;
                let sx = room.aisle() + s as f32 * 1.0;
                let z = room.floor_at(x, y) + SIGN_Z;
                room.add_sign(Sign { zone, count, x: sx, y: y as f32 + 0.5, z });
            }
        }
        start = end;
    }
}

/// The zones in the order they follow each other when they hold equally many files.
const ZONES: [FileClass; 8] = [
    FileClass::Document,
    FileClass::Code,
    FileClass::Image,
    FileClass::Audio,
    FileClass::Video,
    FileClass::Archive,
    FileClass::Binary,
    FileClass::Other,
];

/// The files in zone order: the zone with the most files first (ties: in the order of [`ZONES`]), the view's order
/// within.
fn zone_order(files: &[(ItemIx, FileClass)]) -> Vec<(ItemIx, FileClass)> {
    let mut zones: Vec<(FileClass, Vec<(ItemIx, FileClass)>)> = ZONES.map(|zone| (zone, Vec::new())).into();
    for &file in files {
        if let Some((_, held)) = zones.iter_mut().find(|(zone, _)| *zone == file.1) {
            held.push(file);
        }
    }
    zones.sort_by_key(|(_, held)| std::cmp::Reverse(held.len()));
    zones.into_iter().flat_map(|(_, held)| held).collect()
}

/// The file spots: left of the aisle row by row from the south (each row from the aisle outwards), then right of
/// it; `south` is the row of the southmost files.
fn file_slots(cx: i32, k: i32, rows: i32, south: i32) -> Vec<CellPos> {
    let mut out = Vec::with_capacity((2 * k * rows) as usize);
    for side in [-1, 1] {
        for r in 0..rows {
            for j in 0..k {
                out.push(CellPos { x: cx + side * (2 + 2 * j), y: south - 2 * r });
            }
        }
    }
    out
}

/// The gallery's door cells for `n` doors in the order they fill, with the side each door faces: as many as fit
/// in the middle of the north wall (straight ahead of the aisle); more go along the west wall from the south, the
/// north wall from the west, the east wall from the north. `g` is the gallery's length (rows 1 to `g`).
fn gallery_slots(w: i32, g: i32, n: usize) -> Vec<(CellPos, Facing)> {
    if g == 0 {
        return Vec::new();
    }
    let north = ((w - 3) / 2) as usize;
    if n <= north {
        let first = (north - n) / 2;
        return (first..first + n).map(|k| (CellPos { x: 2 * (k as i32 + 1), y: 0 }, Facing::South)).collect();
    }
    let sides: Vec<i32> = (1..=g).rev().step_by(2).collect();
    let mut out: Vec<(CellPos, Facing)> = sides.iter().map(|&y| (CellPos { x: 0, y }, Facing::East)).collect();
    out.extend((1..=(w - 3) / 2).map(|k| (CellPos { x: 2 * k, y: 0 }, Facing::South)));
    out.extend(sides.iter().rev().map(|&y| (CellPos { x: w - 1, y }, Facing::West)));
    out
}
