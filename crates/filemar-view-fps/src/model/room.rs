//! Rooms of the first-person view. Cells run `x` to the east and `y` to the south; a room is `w` by `h` cells, its
//! outer ring walls. Every cell has a floor and a ceiling height (in wall heights, the entrance's floor at 0), so a
//! room has stairs, terraces and lower parts; walls and doors stand on whole cells from the ground to the sky.
//! [`Style::lay_out`](super::layout::Style::lay_out) lays a room out; files stand on the floor and are not solid, the player walks
//! through them.

use super::plan::WingId;
use filemar_fs::listing::ItemIx;
use filemar_fs::tree::FileClass;
use std::f32::consts::{FRAC_PI_2, PI};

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
    Wing(WingId),
}

impl Opening {
    /// The subfolder behind the door.
    pub(crate) fn folder(self) -> Option<ItemIx> {
        match self {
            Opening::Folder(item) => Some(item),
            Opening::Exit | Opening::Back | Opening::Wing(_) => None,
        }
    }
}

/// A cell of the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CellPos {
    pub x: i32,
    pub y: i32,
}

/// The side something faces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Facing {
    North,
    South,
    East,
    West,
}

impl Facing {
    /// One cell that way.
    pub(crate) fn normal(self) -> (i32, i32) {
        match self {
            Facing::North => (0, -1),
            Facing::South => (0, 1),
            Facing::East => (1, 0),
            Facing::West => (-1, 0),
        }
    }

    /// The heading that looks that way.
    pub(crate) fn angle(self) -> f32 {
        match self {
            Facing::North => -FRAC_PI_2,
            Facing::South => FRAC_PI_2,
            Facing::East => 0.0,
            Facing::West => PI,
        }
    }

    pub(crate) fn opposite(self) -> Facing {
        match self {
            Facing::North => Facing::South,
            Facing::South => Facing::North,
            Facing::East => Facing::West,
            Facing::West => Facing::East,
        }
    }
}

/// Where a player stands and looks: a point (cells) and a heading (radians: 0 east, increasing towards south).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Pose {
    pub x: f32,
    pub y: f32,
    pub angle: f32,
}

/// A door of a room: its place among the room's doors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DoorIx(u16);

impl DoorIx {
    /// The door's place in a list that holds one entry per door of the room.
    pub(crate) fn slot(self) -> usize {
        usize::from(self.0)
    }
}

/// A door: its wall cell, the side it faces (into the room) and the height of the floor in front of it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Door {
    pub at: CellPos,
    pub facing: Facing,
    pub z: f32,
    pub opening: Opening,
}

impl Door {
    /// The point `dist` cells in front of the door's middle.
    pub(crate) fn front(&self, dist: f32) -> (f32, f32) {
        let (nx, ny) = self.facing.normal();
        (self.at.x as f32 + 0.5 + (nx as f32) * (0.5 + dist), self.at.y as f32 + 0.5 + (ny as f32) * (0.5 + dist))
    }

    /// Standing `dist` cells in front of the door, looking at it.
    pub(crate) fn seen_from(&self, dist: f32) -> Pose {
        let (x, y) = self.front(dist);
        Pose { x, y, angle: self.facing.opposite().angle() }
    }

    /// Standing `dist` cells in front of the door, looking into the room.
    pub(crate) fn come_through(&self, dist: f32) -> Pose {
        let (x, y) = self.front(dist);
        Pose { x, y, angle: self.facing.angle() }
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
    Door(DoorIx),
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Room {
    w: i32,
    h: i32,
    cells: Vec<Cell>,
    floors: Vec<f32>,
    ceilings: Vec<f32>,
    doors: Vec<Door>,
    spots: Vec<Spot>,
    signs: Vec<Sign>,
    /// Where the player arrives.
    spawn: Pose,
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
            cells: vec![Cell::Wall; n],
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

    /// The room's doors, the way out first.
    pub(crate) fn doors(&self) -> impl Iterator<Item = (DoorIx, &Door)> {
        self.doors.iter().enumerate().map(|(i, door)| (DoorIx(i as u16), door))
    }

    pub(crate) fn door(&self, d: DoorIx) -> Option<&Door> {
        self.doors.get(d.slot())
    }

    pub(crate) fn spots(&self) -> &[Spot] {
        &self.spots
    }

    pub(crate) fn signs(&self) -> &[Sign] {
        &self.signs
    }

    /// Where the player arrives.
    pub(crate) fn spawn(&self) -> Pose {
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
        self.index(x, y).map_or(Cell::Wall, |i| self.cells[i])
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

    pub(crate) fn door_of(&self, opening: Opening) -> Option<DoorIx> {
        self.doors().find(|(_, door)| door.opening == opening).map(|(d, _)| d)
    }

    /// The spot file `item` stands on.
    pub(crate) fn spot_of(&self, item: ItemIx) -> Option<&Spot> {
        self.spots.iter().find(|s| s.item == item)
    }

    /// The door of the way out (exit or back).
    pub(crate) fn way_out(&self) -> Option<&Door> {
        self.doors.iter().find(|d| matches!(d.opening, Opening::Exit | Opening::Back))
    }

    /// Where to stand to look at file `s`: in the aisle on its row, facing it.
    pub(crate) fn view_of(&self, s: &Spot) -> Pose {
        let (side, facing) = if s.x < self.aisle { (-1.0, Facing::West) } else { (1.0, Facing::East) };
        Pose { x: self.aisle + side * 0.6, y: s.y, angle: facing.angle() }
    }

    pub(super) fn set(&mut self, at: CellPos, cell: Cell) {
        if let Some(i) = self.index(at.x, at.y) {
            self.cells[i] = cell;
        }
    }

    /// Puts door `d` into its wall cell.
    pub(super) fn add_door(&mut self, d: Door) {
        let ix = DoorIx(self.doors.len() as u16);
        self.set(d.at, Cell::Door(ix));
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

    pub(super) fn set_spawn(&mut self, spawn: Pose) {
        self.spawn = spawn;
    }

    pub(super) fn set_heights(&mut self, at: CellPos, floor: f32, ceiling: f32) {
        if let Some(i) = self.index(at.x, at.y) {
            self.floors[i] = floor;
            self.ceilings[i] = ceiling;
        }
    }
}
