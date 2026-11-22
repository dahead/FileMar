//! Rooms of the first-person view. Cells run `x` to the east and `y` to the south; a room is `w` by `h` cells, its
//! outer ring walls. The way out (the parent folder, or in a wing the hall it hangs from) is a door in the middle of
//! the south wall with the spawn point right in front of it, looking north. The other doors fill every second cell
//! of the walls: the north wall first (the one the player sees on arrival), then both side walls from the north
//! end, then the rest of the south wall. Files stand on a grid two cells apart in the middle of the floor; they are
//! not solid, the player walks through them.
//!
//! [`plan`] splits a folder's items (in the view's order) into wings: a folder with at most [`ROOM_MAX`] items is
//! one room; a larger one gets a hall with up to [`FAN`] wing doors, each wing a room or again a hall, so no room is
//! ever larger than one screenful of walking.

use std::ops::Range;

/// The most items (doors and files) one room holds.
pub const ROOM_MAX: usize = 40;
/// The most wing doors of one hall.
pub const FAN: usize = 16;
/// The smallest room (cells, walls included; odd so the exit stands in the middle).
const MIN_SIDE: i32 = 9;
/// Cells between neighboring files.
const PITCH: i32 = 2;

/// What a door leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opening {
    /// The parent folder (the way out of a folder's hall).
    Exit,
    /// The hall a wing hangs from.
    Back,
    /// A subfolder: its item.
    Folder(u32),
    /// A wing of the same folder.
    Wing(u16),
}

/// A door: its wall cell and the direction from it into the room.
#[derive(Clone, Copy, Debug)]
pub struct Door {
    pub x: i32,
    pub y: i32,
    pub nx: i32,
    pub ny: i32,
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

/// A file standing on the floor.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub item: u32,
    pub x: f32,
    pub y: f32,
}

/// What a cell is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    Floor,
    Wall,
    /// A door: its index in [`Room::doors`].
    Door(u16),
}

const WALL: u16 = u16::MAX;
const FLOOR: u16 = u16::MAX - 1;

#[derive(Clone, Debug, Default)]
pub struct Room {
    pub w: i32,
    pub h: i32,
    cells: Vec<u16>,
    pub doors: Vec<Door>,
    pub spots: Vec<Spot>,
    /// Where the player arrives (x, y, angle).
    pub spawn: (f32, f32, f32),
}

impl Room {
    pub fn cell(&self, x: i32, y: i32) -> Cell {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return Cell::Wall;
        }
        match self.cells[(y * self.w + x) as usize] {
            WALL => Cell::Wall,
            FLOOR => Cell::Floor,
            d => Cell::Door(d),
        }
    }

    /// Whether the player cannot stand in the cell.
    pub fn solid(&self, x: i32, y: i32) -> bool {
        self.cell(x, y) != Cell::Floor
    }

    pub fn door_of(&self, opening: Opening) -> Option<usize> {
        self.doors.iter().position(|d| d.opening == opening)
    }

    pub fn spot_of(&self, item: u32) -> Option<usize> {
        self.spots.iter().position(|s| s.item == item)
    }

    /// The door of the way out (exit or back).
    pub fn way_out(&self) -> Option<&Door> {
        self.doors.iter().find(|d| matches!(d.opening, Opening::Exit | Opening::Back))
    }

    /// Lays out a room with the way out `out`, the other doors `doors` and the files `files` (in this order).
    /// `keep` places the files of an earlier room of the same size on their old spots (live changes), the new ones
    /// on the free spots.
    pub fn build(out: Opening, doors: &[Opening], files: &[u32], keep: Option<&Room>) -> Room {
        let cols = (files.len() as f32).sqrt().ceil().max(1.0) as i32;
        let rows = ((files.len() as i32 + cols - 1) / cols).max(1);
        let mut w = (PITCH * cols + 5).max(MIN_SIDE) | 1;
        let mut h = (PITCH * rows + 6).max(MIN_SIDE);
        let mut grow_w = true;
        while slots(w, h).count() < doors.len() {
            if grow_w {
                w += 2;
            } else {
                h += 2;
            }
            grow_w = !grow_w;
        }
        let mut room = Room { w, h, cells: vec![FLOOR; (w * h) as usize], ..Default::default() };
        for x in 0..w {
            room.set(x, 0, WALL);
            room.set(x, h - 1, WALL);
        }
        for y in 0..h {
            room.set(0, y, WALL);
            room.set(w - 1, y, WALL);
        }
        let cx = w / 2;
        room.add_door(Door { x: cx, y: h - 1, nx: 0, ny: -1, opening: out });
        for (&(x, y, nx, ny), &opening) in slots(w, h).collect::<Vec<_>>().iter().zip(doors) {
            room.add_door(Door { x, y, nx, ny, opening });
        }
        room.spawn = (cx as f32 + 0.5, (h - 2) as f32 + 0.5, -std::f32::consts::FRAC_PI_2);
        room.place_files(files, cols, rows, keep.filter(|k| k.w == w && k.h == h));
        room
    }

    fn set(&mut self, x: i32, y: i32, v: u16) {
        self.cells[(y * self.w + x) as usize] = v;
    }

    fn add_door(&mut self, d: Door) {
        let i = self.doors.len() as u16;
        self.set(d.x, d.y, i);
        self.doors.push(d);
    }

    /// The files on a grid centered in the room, north of the two rows kept free in front of the exit.
    fn place_files(&mut self, files: &[u32], cols: i32, rows: i32, keep: Option<&Room>) {
        let (w, h) = (self.w, self.h);
        let x0 = (w - (PITCH * (cols - 1) + 1)) / 2;
        let y0 = ((h - 3) - (PITCH * (rows - 1) + 1)) / 2 + 1;
        let spot = |i: i32| {
            let (c, r) = (i % cols, i / cols);
            ((x0 + PITCH * c) as f32 + 0.5, (y0 + PITCH * r) as f32 + 0.5)
        };
        let capacity = (cols * rows) as usize;
        let mut taken = vec![false; capacity];
        let mut placed: Vec<Option<(f32, f32)>> = vec![None; files.len()];
        if let Some(old) = keep {
            for (k, &item) in files.iter().enumerate() {
                let Some(s) = old.spots.iter().find(|s| s.item == item) else { continue };
                let (dx, dy) = ((s.x - 0.5) as i32 - x0, (s.y - 0.5) as i32 - y0);
                let (c, r) = (dx / PITCH, dy / PITCH);
                let on_grid = dx >= 0 && dy >= 0 && dx % PITCH == 0 && dy % PITCH == 0 && c < cols;
                let i = (r * cols + c) as usize;
                if on_grid && i < capacity && !taken[i] {
                    taken[i] = true;
                    placed[k] = Some(spot(i as i32));
                }
            }
        }
        let mut free = (0..capacity).filter(|&i| !taken[i]);
        for (k, &item) in files.iter().enumerate() {
            let at = placed[k].or_else(|| free.next().map(|i| spot(i as i32)));
            if let Some((x, y)) = at {
                self.spots.push(Spot { item, x, y });
            }
        }
    }
}

/// The door cells of a `w` by `h` room in the order they fill, with the direction into the room.
fn slots(w: i32, h: i32) -> impl Iterator<Item = (i32, i32, i32, i32)> {
    let cx = w / 2;
    let north = (1..=(w - 3) / 2).map(|k| (2 * k, 0, 0, 1));
    let sides = (1..=(h - 3) / 2).flat_map(move |k| [(0, 2 * k, 1, 0), (w - 1, 2 * k, -1, 0)]);
    let south = (1..=(w - 3) / 2).map(move |k| (2 * k, h - 1, 0, -1)).filter(move |&(x, ..)| (x - cx).abs() > 1);
    north.chain(sides).chain(south)
}

/// A wing: the items it holds (positions in the view's order), the wing it hangs from and its own wings.
#[derive(Clone, Debug)]
pub struct Wing {
    pub parent: Option<u16>,
    pub range: Range<usize>,
    pub children: Vec<u16>,
}

/// A folder's rooms: wing 0 is the hall the player enters.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub wings: Vec<Wing>,
}

impl Plan {
    /// The room (wing without wings of its own) that holds view position `pos`.
    pub fn leaf_of(&self, pos: usize) -> u16 {
        let mut w = 0u16;
        loop {
            let wing = &self.wings[w as usize];
            match wing.children.iter().find(|&&c| self.wings[c as usize].range.contains(&pos)) {
                Some(&c) => w = c,
                None => return w,
            }
        }
    }
}

/// Splits `n` items into wings.
pub fn plan(n: usize) -> Plan {
    let mut plan = Plan { wings: Vec::new() };
    split(&mut plan, 0..n, None);
    plan
}

fn split(plan: &mut Plan, range: Range<usize>, parent: Option<u16>) -> u16 {
    let index = plan.wings.len() as u16;
    plan.wings.push(Wing { parent, range: range.clone(), children: Vec::new() });
    let len = range.len();
    if len <= ROOM_MAX {
        return index;
    }
    // Each wing below holds at most `cap` items: rooms as full as they can be, no level more than needed.
    let mut cap = ROOM_MAX;
    while cap * FAN < len {
        cap *= FAN;
    }
    let parts = len.div_ceil(cap);
    let mut children = Vec::with_capacity(parts);
    for k in 0..parts {
        let (a, b) = (range.start + len * k / parts, range.start + len * (k + 1) / parts);
        children.push(split(plan, a..b, Some(index)));
    }
    plan.wings[index as usize].children = children;
    index
}
