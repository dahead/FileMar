//! Rooms of the first-person view. Cells run `x` to the east and `y` to the south; a room is `w` by `h` cells, its
//! outer ring walls. Every cell has a floor and a ceiling height (in wall heights, the entrance's floor at 0), so a
//! room has stairs, terraces and lower parts; walls and doors stand on whole cells from the ground to the sky.
//! [`Style::lay_out`](super::layout::Style::lay_out) lays a room out; files stand on the floor and are not solid, the player walks
//! through them.

use filemar_fs::listing::ItemIx;
use filemar_fs::tree::FileClass;

/// What a door leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Opening {
    /// The parent folder (the way out of a folder's hall).
    Exit,
    /// The hall a wing hangs from.
    Back,
    /// A subfolder: its item.
    Folder(ItemIx),
    /// A wing of the same folder.
    Wing(u16),
}

/// A door: its wall cell, the direction from it into the room and the height of the floor in front of it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Door {
    pub x: i32,
    pub y: i32,
    pub nx: i32,
    pub ny: i32,
    pub z: f32,
    pub opening: Opening,
}

impl Door {
    /// The point `dist` cells in front of the door's middle.
    pub(crate) fn front(&self, dist: f32) -> (f32, f32) {
        (self.x as f32 + 0.5 + (self.nx as f32) * (0.5 + dist), self.y as f32 + 0.5 + (self.ny as f32) * (0.5 + dist))
    }

    /// The angle looking at the door from in front of it.
    pub(crate) fn facing(&self) -> f32 {
        (-(self.ny as f32)).atan2(-(self.nx as f32))
    }
}

/// A file standing on the floor, with the zone it stands in: the zone of its class of files.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Spot {
    pub item: ItemIx,
    pub x: f32,
    pub y: f32,
    pub zone: FileClass,
}

/// The sign at the aisle where a zone's files begin (on each side of the aisle it fills).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sign {
    pub zone: FileClass,
    /// The zone's files in the whole room.
    pub count: u32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// What a cell is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cell {
    Floor,
    Wall,
    /// A door: its index in [`Room::doors`].
    Door(u16),
}

pub(super) const WALL: u16 = u16::MAX;
pub(super) const FLOOR: u16 = u16::MAX - 1;

#[derive(Clone, Debug, Default)]
pub(crate) struct Room {
    w: i32,
    h: i32,
    cells: Vec<u16>,
    floors: Vec<f32>,
    ceilings: Vec<f32>,
    doors: Vec<Door>,
    spots: Vec<Spot>,
    signs: Vec<Sign>,
    /// Where the player arrives (x, y, angle).
    spawn: (f32, f32, f32),
    /// The aisle's middle (x of its cells' centers): where the player stands to look at a file.
    aisle: f32,
}

impl Room {
    /// A room of `w` by `h` wall cells with ceilings at `ceiling` and the aisle at `aisle`, to be laid out.
    pub(super) fn new(w: i32, h: i32, ceiling: f32, aisle: f32) -> Room {
        let n = (w * h) as usize;
        Room {
            w,
            h,
            cells: vec![WALL; n],
            floors: vec![0.0; n],
            ceilings: vec![ceiling; n],
            aisle,
            ..Default::default()
        }
    }

    pub(crate) fn w(&self) -> i32 {
        self.w
    }

    pub(crate) fn h(&self) -> i32 {
        self.h
    }

    pub(crate) fn doors(&self) -> &[Door] {
        &self.doors
    }

    pub(crate) fn spots(&self) -> &[Spot] {
        &self.spots
    }

    pub(crate) fn signs(&self) -> &[Sign] {
        &self.signs
    }

    /// Where the player arrives (x, y, angle).
    pub(crate) fn spawn(&self) -> (f32, f32, f32) {
        self.spawn
    }

    /// The aisle's middle (x of its cells' centers): where the player stands to look at a file.
    pub(crate) fn aisle(&self) -> f32 {
        self.aisle
    }

    #[inline]
    fn index(&self, x: i32, y: i32) -> Option<usize> {
        (x >= 0 && y >= 0 && x < self.w && y < self.h).then(|| (y * self.w + x) as usize)
    }

    pub(crate) fn cell(&self, x: i32, y: i32) -> Cell {
        match self.index(x, y).map(|i| self.cells[i]) {
            None | Some(WALL) => Cell::Wall,
            Some(FLOOR) => Cell::Floor,
            Some(d) => Cell::Door(d),
        }
    }

    /// Whether the player cannot stand in the cell.
    pub(crate) fn solid(&self, x: i32, y: i32) -> bool {
        self.cell(x, y) != Cell::Floor
    }

    /// The floor height of cell `(x, y)` (0 outside).
    #[inline]
    pub(crate) fn floor_at(&self, x: i32, y: i32) -> f32 {
        self.index(x, y).map_or(0.0, |i| self.floors[i])
    }

    /// The ceiling height of cell `(x, y)` (1 outside).
    #[inline]
    pub(crate) fn ceiling_at(&self, x: i32, y: i32) -> f32 {
        self.index(x, y).map_or(1.0, |i| self.ceilings[i])
    }

    /// The floor height under point `(x, y)`.
    pub(crate) fn ground(&self, x: f32, y: f32) -> f32 {
        self.floor_at(x.floor() as i32, y.floor() as i32)
    }

    pub(crate) fn door_of(&self, opening: Opening) -> Option<usize> {
        self.doors.iter().position(|d| d.opening == opening)
    }

    pub(crate) fn spot_of(&self, item: ItemIx) -> Option<usize> {
        self.spots.iter().position(|s| s.item == item)
    }

    /// The door of the way out (exit or back).
    pub(crate) fn way_out(&self) -> Option<&Door> {
        self.doors.iter().find(|d| matches!(d.opening, Opening::Exit | Opening::Back))
    }

    /// Where to stand to look at file `s`: in the aisle on its row, facing it.
    pub(crate) fn view_of(&self, s: &Spot) -> (f32, f32, f32) {
        let side = if s.x < self.aisle { -1.0 } else { 1.0 };
        let x = self.aisle + side * 0.6;
        let angle = if side < 0.0 { std::f32::consts::PI } else { 0.0 };
        (x, s.y, angle)
    }

    pub(super) fn set(&mut self, x: i32, y: i32, v: u16) {
        if let Some(i) = self.index(x, y) {
            self.cells[i] = v;
        }
    }

    /// Puts door `d` into its wall cell.
    pub(super) fn add_door(&mut self, d: Door) {
        let i = self.doors.len() as u16;
        self.set(d.x, d.y, i);
        self.doors.push(d);
    }

    /// Keeps the spots `keep` returns true for; it may change them (the files' indices after a refresh).
    pub(crate) fn keep_spots(&mut self, keep: impl FnMut(&mut Spot) -> bool) {
        self.spots.retain_mut(keep);
    }

    pub(super) fn add_spot(&mut self, spot: Spot) {
        self.spots.push(spot);
    }

    pub(super) fn add_sign(&mut self, sign: Sign) {
        self.signs.push(sign);
    }

    pub(super) fn set_spawn(&mut self, spawn: (f32, f32, f32)) {
        self.spawn = spawn;
    }

    pub(super) fn set_heights(&mut self, x: i32, y: i32, floor: f32, ceiling: f32) {
        if let Some(i) = self.index(x, y) {
            self.floors[i] = floor;
            self.ceilings[i] = ceiling;
        }
    }
}
