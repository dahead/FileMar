//! Rooms of the first-person view. Cells run `x` to the east and `y` to the south; a room is `w` by `h` cells, its
//! outer ring walls. Every cell has a floor and a ceiling height (in wall heights, the entrance's floor at 0), so a
//! room has stairs, terraces and lower parts; walls and doors stand on whole cells from the ground to the sky.
//! [`Style::lay_out`](super::layout::Style::lay_out) lays a room out; files stand on the floor and are not solid, the player walks
//! through them.

use crate::listing::ItemIx;

/// What a door leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opening {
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
pub struct Door {
    pub x: i32,
    pub y: i32,
    pub nx: i32,
    pub ny: i32,
    pub z: f32,
    pub opening: Opening,
}

impl Door {
    /// The point `dist` cells in front of the door's middle.
    pub fn front(&self, dist: f32) -> (f32, f32) {
        (self.x as f32 + 0.5 + (self.nx as f32) * (0.5 + dist), self.y as f32 + 0.5 + (self.ny as f32) * (0.5 + dist))
    }

    /// The angle looking at the door from in front of it.
    pub fn facing(&self) -> f32 {
        (-(self.ny as f32)).atan2(-(self.nx as f32))
    }
}

/// A file standing on the floor, with the zone (kind of file) it stands in.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub item: ItemIx,
    pub x: f32,
    pub y: f32,
    pub zone: u8,
}

/// The sign at the aisle where a zone's files begin (on each side of the aisle it fills).
#[derive(Clone, Copy, Debug)]
pub struct Sign {
    pub zone: u8,
    /// The zone's files in the whole room.
    pub count: u32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// What a cell is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    Floor,
    Wall,
    /// A door: its index in [`Room::doors`].
    Door(u16),
}

pub(super) const WALL: u16 = u16::MAX;
pub(super) const FLOOR: u16 = u16::MAX - 1;

#[derive(Clone, Debug, Default)]
pub struct Room {
    pub w: i32,
    pub h: i32,
    pub(super) cells: Vec<u16>,
    pub(super) floors: Vec<f32>,
    pub(super) ceilings: Vec<f32>,
    pub doors: Vec<Door>,
    pub spots: Vec<Spot>,
    pub signs: Vec<Sign>,
    /// Where the player arrives (x, y, angle).
    pub spawn: (f32, f32, f32),
    /// The aisle's middle (x of its cells' centers): where the player stands to look at a file.
    pub(crate) aisle: f32,
}

impl Room {
    #[inline]
    fn index(&self, x: i32, y: i32) -> Option<usize> {
        (x >= 0 && y >= 0 && x < self.w && y < self.h).then(|| (y * self.w + x) as usize)
    }

    pub fn cell(&self, x: i32, y: i32) -> Cell {
        match self.index(x, y).map(|i| self.cells[i]) {
            None | Some(WALL) => Cell::Wall,
            Some(FLOOR) => Cell::Floor,
            Some(d) => Cell::Door(d),
        }
    }

    /// Whether the player cannot stand in the cell.
    pub fn solid(&self, x: i32, y: i32) -> bool {
        self.cell(x, y) != Cell::Floor
    }

    /// The floor height of cell `(x, y)` (0 outside).
    #[inline]
    pub fn floor_at(&self, x: i32, y: i32) -> f32 {
        self.index(x, y).map_or(0.0, |i| self.floors[i])
    }

    /// The ceiling height of cell `(x, y)` (1 outside).
    #[inline]
    pub fn ceiling_at(&self, x: i32, y: i32) -> f32 {
        self.index(x, y).map_or(1.0, |i| self.ceilings[i])
    }

    /// The floor height under point `(x, y)`.
    pub fn ground(&self, x: f32, y: f32) -> f32 {
        self.floor_at(x.floor() as i32, y.floor() as i32)
    }

    pub fn door_of(&self, opening: Opening) -> Option<usize> {
        self.doors.iter().position(|d| d.opening == opening)
    }

    pub fn spot_of(&self, item: ItemIx) -> Option<usize> {
        self.spots.iter().position(|s| s.item == item)
    }

    /// The door of the way out (exit or back).
    pub fn way_out(&self) -> Option<&Door> {
        self.doors.iter().find(|d| matches!(d.opening, Opening::Exit | Opening::Back))
    }

    /// Where to stand to look at file `s`: in the aisle on its row, facing it.
    pub fn view_of(&self, s: &Spot) -> (f32, f32, f32) {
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

    pub(super) fn set_heights(&mut self, x: i32, y: i32, floor: f32, ceiling: f32) {
        if let Some(i) = self.index(x, y) {
            self.floors[i] = floor;
            self.ceilings[i] = ceiling;
        }
    }
}
