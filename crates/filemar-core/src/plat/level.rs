//! A level: the items of (a part of) a folder laid out from left to right in the list's order. Units are tiles
//! (16 pixels), `y` grows downwards. The ground is one flat floor without pits; a file stands on it or on a low
//! ledge three tiles up (which ledge depends only on a hash of its name, so a new file changes the level only where
//! it comes in); doors (subfolders) always stand on the ground. A signpost stands where a sort group starts, hidden
//! items lie in a secret area (a darker alcove). The left end holds the way up to the parent folder (or back to the
//! previous part), the right end the way on (the next part or the next folder beside this one).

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
/// The width of a file's slot, a door's and a signpost's.
pub const FILE_W: f32 = 3.0;
pub const DOOR_W: f32 = 4.0;
pub const POST_W: f32 = 3.0;
/// The most items in one part of a level.
pub const PART_ITEMS: usize = 200;
/// How close (tiles) the character must stand to a way at either end to take it.
pub const WAY_REACH: f32 = 1.6;

/// An item to place.
#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub item: u32,
    /// A folder (or a link to one): a door on the ground.
    pub door: bool,
    pub hidden: bool,
    /// A hash of the name: decides ground or ledge.
    pub key: u64,
    pub sign: Sign,
}

/// A placed item.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Object {
    pub item: u32,
    pub door: bool,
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
        let mut last = before;
        for (k, e) in entries.iter().enumerate() {
            let pos = first + k;
            if e.sign != Sign::None && last != Some(e.sign) {
                l.posts.push(Post { x: x + POST_W / 2.0, sign: e.sign, pos });
                x += POST_W;
            }
            last = Some(e.sign);
            let w = if e.door { DOOR_W } else { FILE_W };
            let high = !e.door && !e.hidden && e.key % 5 < 2;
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
            l.objects.push(Object {
                item: e.item,
                door: e.door,
                hidden: e.hidden,
                x: x + w / 2.0,
                y,
                x0: x,
                x1: x + w,
                pos,
            });
            x += w;
        }
        l.width = x + END;
        l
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
