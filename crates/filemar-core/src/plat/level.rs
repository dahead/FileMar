//! A level: the items of (a part of) a folder laid out from left to right in the list's order. Units are tiles
//! (16 pixels), `y` grows downwards. Two tracks share the x axis: the files stand in the foreground on a flat floor
//! without pits, on the ground or on a low ledge three tiles up (which ledge depends only on a hash of the name, so
//! a new file changes the level only where it comes in); the subfolders are narrow houses in a row behind them,
//! each at the place its sort position has among the files (a folder sorted among the "P" files stands behind
//! them), pushed right only by the house before it, so folders sorted first form a row of their own along the
//! level's start while the files start there as well. A signpost stands where a sort group of the files starts,
//! hidden files lie in a secret area (a darker alcove). The left end holds the way up to the parent folder (or back
//! to the previous part), the right end the way on (the next part or the next folder beside this one).

use super::house::{HOUSE_W, House};
use super::sign::Sign;

/// Pixels per tile.
pub const TILE_PX: usize = 16;
/// The top of the ground and of the floating ledges (the feet's height when standing on them).
pub const GROUND: f32 = 11.0;
pub const LEDGE: f32 = 8.0;
/// How thick a ledge is drawn.
pub const LEDGE_THICK: f32 = 0.5;
/// The space at the start (with the way up in its middle) and at the end (with the way on).
pub const START: f32 = 7.0;
pub const END: f32 = 7.0;
pub const WAY_UP_X: f32 = 3.0;
/// The width of a file's slot and a signpost's.
pub const FILE_W: f32 = 3.0;
pub const POST_W: f32 = 3.0;
/// The most items in one part of a level.
pub const PART_ITEMS: usize = 200;
/// How close (tiles) the character must stand to a way at either end to take it.
pub const WAY_REACH: f32 = 1.6;

/// An item to place.
#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub item: u32,
    /// A folder (or a link to one): a house in the back row.
    pub folder: bool,
    pub hidden: bool,
    /// A hash of the name: decides ground or ledge.
    pub key: u64,
    pub sign: Sign,
}

/// A placed file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Object {
    pub item: u32,
    pub hidden: bool,
    /// The middle of its slot and the floor it stands on.
    pub x: f32,
    pub y: f32,
    /// Its slot.
    pub x0: f32,
    pub x1: f32,
    /// Its position in the list's order (over all parts).
    pub pos: usize,
}

/// A floating ledge, passable from below.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ledge {
    pub x0: f32,
    pub x1: f32,
    pub y: f32,
}

/// A signpost.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Post {
    pub x: f32,
    pub sign: Sign,
    /// The list position of the group's first item.
    pub pos: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Level {
    pub width: f32,
    pub objects: Vec<Object>,
    pub houses: Vec<House>,
    pub ledges: Vec<Ledge>,
    pub posts: Vec<Post>,
    /// The x ranges of the secret areas (runs of hidden items).
    pub secrets: Vec<(f32, f32)>,
}

impl Level {
    /// Lays out `entries`, the first of them at list position `first`; `before` is the sort group of the item
    /// before them (`None` at the start), so a part that continues a group starts without a new signpost.
    pub fn build(entries: &[Entry], first: usize, before: Option<Sign>) -> Level {
        let mut l = Level::default();
        let mut x = START;
        let mut houses_end = START;
        let mut last = before;
        for (k, e) in entries.iter().enumerate() {
            let pos = first + k;
            if e.folder {
                let x0 = x.max(houses_end);
                houses_end = x0 + HOUSE_W;
                let x1 = houses_end;
                l.houses.push(House { item: e.item, hidden: e.hidden, x0, x1, x: (x0 + x1) / 2.0, pos });
                continue;
            }
            if e.sign != Sign::None && last != Some(e.sign) {
                l.posts.push(Post { x: x + POST_W / 2.0, sign: e.sign, pos });
                x += POST_W;
            }
            last = Some(e.sign);
            let w = FILE_W;
            let high = !e.hidden && e.key % 5 < 2;
            let y = if high { LEDGE } else { GROUND };
            if high {
                match l.ledges.last_mut() {
                    Some(prev) if (prev.x1 - x).abs() < 0.01 => prev.x1 = x + w,
                    _ => l.ledges.push(Ledge { x0: x, x1: x + w, y }),
                }
            }
            if e.hidden {
                match l.secrets.last_mut() {
                    Some(prev) if (prev.1 - x).abs() < 0.01 => prev.1 = x + w,
                    _ => l.secrets.push((x, x + w)),
                }
            }
            l.objects.push(Object { item: e.item, hidden: e.hidden, x: x + w / 2.0, y, x0: x, x1: x + w, pos });
            x += w;
        }
        l.width = x.max(houses_end) + END;
        l
    }

    /// The house the character at `x` stands in front of.
    pub fn house_at(&self, x: f32) -> Option<usize> {
        let k = self.houses.partition_point(|h| h.x1 <= x);
        self.houses.get(k).filter(|h| h.x0 <= x).map(|_| k)
    }

    /// The x of list position `pos` in this part: its file's or its house's middle.
    pub fn x_of_pos(&self, pos: usize) -> Option<f32> {
        let file = self.objects.iter().find(|o| o.pos == pos).map(|o| o.x);
        file.or_else(|| self.houses.iter().find(|h| h.pos == pos).map(|h| h.x))
    }

    /// The x of the way on at the right end.
    pub fn way_on_x(&self) -> f32 {
        self.width - END / 2.0
    }

    /// The object the character stands at: its slot holds `x` and it stands on the floor the feet are on.
    pub fn object_at(&self, x: f32, feet: f32) -> Option<usize> {
        let k = self.objects.partition_point(|o| o.x1 <= x);
        let o = self.objects.get(k)?;
        (o.x0 <= x && (o.y - feet).abs() < 0.35).then_some(k)
    }

    /// The object with list item `item`.
    pub fn object_of(&self, item: u32) -> Option<usize> {
        self.objects.iter().position(|o| o.item == item)
    }

    /// The ledge under `x` at height `y` (within a little slack at its ends).
    pub fn ledge_at(&self, x: f32, y: f32) -> Option<&Ledge> {
        self.ledges.iter().find(|l| (l.y - y).abs() < 0.01 && x >= l.x0 - 0.2 && x <= l.x1 + 0.2)
    }

    /// The highest landing between the feet's heights `from` and `to` (falling) at `x`: a ledge (unless `skip_ledges`)
    /// or the ground.
    pub fn landing(&self, x: f32, from: f32, to: f32, skip_ledges: bool) -> Option<f32> {
        if !skip_ledges {
            let hit =
                self.ledges.iter().filter(|l| x >= l.x0 - 0.2 && x <= l.x1 + 0.2 && from <= l.y + 0.001 && to >= l.y);
            if let Some(l) = hit.min_by(|a, b| a.y.total_cmp(&b.y)) {
                return Some(l.y);
            }
        }
        (to >= GROUND).then_some(GROUND)
    }
}
