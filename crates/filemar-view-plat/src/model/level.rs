//! A level: the items of (a part of) a folder laid out from left to right in the list's order. Units are tiles
//! (16 pixels), `y` grows downwards. Two tracks share the x axis. In front, every file (or stack of related files)
//! stands on its pedestal in the [`terrain`](super::terrain), as high as its size class; where a sort group of
//! the files starts, a small gap holds its signpost, as low as the lower of its neighbors (zones differ by their
//! ground's color and pattern, never by height). Behind, the subfolders are narrow houses on a terrace, each at the
//! place its sort position has among the files (a folder sorted among the "P" files stands behind them), pushed
//! right only by the house before it, so folders sorted first form a row of their own along the level's start
//! while the files start there as well. Hidden files lie in a secret area (a darker alcove). The left end holds the
//! way up to the parent folder (or back to the previous part), the right end the way on (the next part or the next
//! folder beside this one).

use super::house::{HOUSE_W, House};
use super::sign::Sign;
use super::terrain::{FloorKind, SizeClass, Terrain};
use filemar_fs::listing::ItemIx;

/// Pixels per tile.
pub(crate) const TILE_PX: usize = 16;
/// The baseline: the top of the plain ground, and of a pedestal of the smallest class.
pub(crate) const GROUND: f32 = 11.0;
/// How far the houses' terrace lies above the baseline (as high as the highest pedestal).
pub(crate) const TERRACE: f32 = 4.0;
/// The space at the start (with the way up in its middle) and at the end (with the way on).
pub(super) const START: f32 = 7.0;
pub(crate) const END: f32 = 7.0;
pub(crate) const WAY_UP_X: f32 = 3.0;
/// The width of a file's slot (its pedestal) and of the gap with a signpost.
pub(crate) const FILE_W: f32 = 3.0;
pub(crate) const GAP_W: f32 = 2.0;
/// The most items in one part of a level.
pub(crate) const PART_ITEMS: usize = 200;
/// How close (tiles) the character must stand to a way at either end to take it.
pub(crate) const WAY_REACH: f32 = 1.6;

/// An item to place.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Entry {
    pub item: ItemIx,
    /// Its position in the list's order (over all parts; a stack: of its first file).
    pub pos: usize,
    /// A folder (or a link to one): a house in the back row.
    pub folder: bool,
    pub hidden: bool,
    pub sign: Sign,
    /// Bytes (of a stack: of all its files).
    pub size: u64,
    /// The files it stands for: 1, or more for a stack of related files.
    pub count: u32,
    /// One of the files of a stack that is fanned out.
    pub fanned: bool,
}

/// A placed file or stack on its pedestal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Object {
    pub item: ItemIx,
    pub hidden: bool,
    /// The middle of its slot and the floor it stands on.
    pub x: f32,
    pub y: f32,
    /// Its slot.
    pub x0: f32,
    pub x1: f32,
    /// Its position in the list's order (over all parts).
    pub pos: usize,
    /// Its size class (the pedestal's height).
    pub class: SizeClass,
    pub count: u32,
    pub fanned: bool,
}

/// A signpost.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Post {
    pub x: f32,
    pub sign: Sign,
    /// The list position of the group's first item.
    pub pos: usize,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Level {
    pub width: f32,
    pub terrain: Terrain,
    pub objects: Vec<Object>,
    pub houses: Vec<House>,
    pub posts: Vec<Post>,
    /// Where each zone (sort group) starts, from the left; the first starts at 0.
    pub zones: Vec<f32>,
    /// The x ranges of the secret areas (runs of hidden files).
    pub secrets: Vec<(f32, f32)>,
}

impl Level {
    /// Lays out `entries` in their order; `before` is the sort group of the file before them (`None` at the start),
    /// so a part that continues a group starts without a new signpost.
    pub(crate) fn build(entries: &[Entry], before: Option<Sign>) -> Level {
        let mut l = Level { zones: vec![0.0], ..Default::default() };
        let t = &mut l.terrain;
        t.push(START, GROUND, FloorKind::Ground, GROUND);
        let mut houses_end = START;
        let mut last = before;
        for e in entries {
            let pos = e.pos;
            let x = t.end();
            if e.folder {
                let x0 = x.max(houses_end);
                houses_end = x0 + HOUSE_W;
                let x1 = houses_end;
                l.houses.push(House { item: e.item, hidden: e.hidden, x0, x1, x: f32::midpoint(x0, x1), pos });
                continue;
            }
            let class = SizeClass::of(e.size);
            let y = GROUND - class.pedestal_height();
            if e.sign != Sign::None && last != Some(e.sign) {
                let gap_y = t.floors().last().map_or(GROUND, |f| f.y).max(y);
                t.push(GAP_W, gap_y, FloorKind::Gap, GROUND);
                let f = t.floors()[t.floors().len() - 1];
                l.posts.push(Post { x: f32::midpoint(f.x0, f.x1), sign: e.sign, pos });
                l.zones.push(f.x0);
            }
            last = Some(e.sign);
            t.push(FILE_W, y, FloorKind::Pedestal, GROUND);
            let f = t.floors()[t.floors().len() - 1];
            if e.hidden {
                match l.secrets.last_mut() {
                    Some(prev) if (prev.1 - f.x0).abs() < 0.01 => prev.1 = f.x1,
                    _ => l.secrets.push((f.x0, f.x1)),
                }
            }
            l.objects.push(Object {
                item: e.item,
                hidden: e.hidden,
                x: f32::midpoint(f.x0, f.x1),
                y,
                x0: f.x0,
                x1: f.x1,
                pos,
                class,
                count: e.count,
                fanned: e.fanned,
            });
        }
        let to_end = (houses_end - t.end()).max(0.0) + END;
        t.push(to_end, GROUND, FloorKind::Ground, GROUND);
        l.width = t.end();
        l
    }

    /// The x of the way on at the right end.
    pub(crate) fn way_on_x(&self) -> f32 {
        self.width - END / 2.0
    }

    /// The highest floor under a body from `x0` to `x1`.
    pub(crate) fn top(&self, x0: f32, x1: f32) -> f32 {
        self.terrain.top(x0, x1, GROUND)
    }

    /// The floor's top under `x`.
    pub(crate) fn floor_at(&self, x: f32) -> f32 {
        self.top(x, x)
    }

    /// The object the character stands at: its slot holds `x` and it stands on the floor the feet are on.
    pub(crate) fn object_at(&self, x: f32, feet: f32) -> Option<usize> {
        let k = self.objects.partition_point(|o| o.x1 <= x);
        let o = self.objects.get(k)?;
        (o.x0 <= x && (o.y - feet).abs() < 0.35).then_some(k)
    }

    /// The house the character at `x` stands in front of.
    pub(crate) fn house_at(&self, x: f32) -> Option<usize> {
        let k = self.houses.partition_point(|h| h.x1 <= x);
        self.houses.get(k).filter(|h| h.x0 <= x).map(|_| k)
    }

    /// The zone (sort group, counted from the left) at `x`.
    pub(crate) fn zone_at(&self, x: f32) -> usize {
        self.zones.partition_point(|&z| z <= x).saturating_sub(1)
    }
}
