//! A level: the items of (a part of) a folder laid out from left to right in the list's order. Units are tiles
//! (16 pixels), `y` grows downwards. Two tracks share the x axis. In front, every file (or stack of related files)
//! stands on its pedestal in the [`terrain`](super::terrain), as high as its size class; the files of one group
//! ([`zone`](super::zone)) form a zone, which differs from its neighbors by its ground's color and pattern and the
//! banner on the back wall, never by height or a gap. Behind, the subfolders are narrow houses on a terrace, each at the
//! place its sort position has among the files (a folder sorted among the "P" files stands behind them), pushed
//! right only by the house before it, so folders sorted first form a row of their own along the level's start
//! while the files start there as well. Hidden files lie in a secret area (a darker alcove). The left end holds the
//! way up to the parent folder (or back to the previous part), the right end the way on (the next part or the next
//! folder beside this one).

use super::body::Facing;
use super::house::{HOUSE_W, House};
use super::terrain::{FloorKind, SizeClass, Span, Terrain};
use super::zone::ZoneName;
use filemar_fs::listing::{ItemIx, Row, Rows};
use std::ops::Index;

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
/// The width of a file's slot (its pedestal).
pub(crate) const FILE_W: f32 = 3.0;
/// The most items in one part of a level.
const PART_ITEMS: usize = 200;
/// How close (tiles) the character must stand to a way at either end to take it.
pub(crate) const WAY_REACH: f32 = 1.6;

/// A part of a folder's level: a folder with more items than one level holds is cut into parts of
/// [`PART_ITEMS`] items in the list's order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct PartIx(usize);

impl PartIx {
    /// The part that shows list row `row`.
    pub(crate) fn of(row: Row) -> PartIx {
        PartIx(row.as_usize() / PART_ITEMS)
    }

    /// How many parts the level of a list of `shown` items has (at least one).
    pub(crate) fn count(shown: usize) -> usize {
        shown.div_ceil(PART_ITEMS).max(1)
    }

    /// The parts of the level of a list of `shown` items, in order.
    pub(crate) fn all(shown: usize) -> impl Iterator<Item = PartIx> {
        (0..Self::count(shown)).map(PartIx)
    }

    /// The last part of the level of a list of `shown` items.
    pub(crate) fn last(shown: usize) -> PartIx {
        PartIx(Self::count(shown) - 1)
    }

    /// The part's number as the user counts: the first is 1.
    pub(crate) fn number(self) -> usize {
        self.0 + 1
    }

    /// The part before this one.
    pub(crate) fn prev(self) -> Option<PartIx> {
        self.0.checked_sub(1).map(PartIx)
    }

    /// The part after this one in the level of a list of `shown` items.
    pub(crate) fn next(self, shown: usize) -> Option<PartIx> {
        (self.0 + 1 < Self::count(shown)).then_some(PartIx(self.0 + 1))
    }

    /// The list row of the part's first item.
    pub(crate) fn first_row(self) -> Row {
        Row::new(self.0 * PART_ITEMS)
    }

    /// The list rows the part shows of a list of `shown` items.
    pub(crate) fn rows(self, shown: usize) -> Rows {
        let start = (self.0 * PART_ITEMS).min(shown);
        Rows::new(Row::new(start), Row::new((start + PART_ITEMS).min(shown)))
    }
}

/// The place of a file object in a level's objects, from the left.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ObjectIx(usize);

/// The place of a house in a level's back row, from the left.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct HouseIx(usize);

/// What an entry is placed as.
#[derive(Clone, Copy, Debug)]
pub(crate) enum EntryKind {
    /// A folder (or a link to one): a house in the back row.
    House,
    /// A file, or a stack of related files, on a pedestal.
    File {
        /// Bytes (of a stack: of all its files).
        size: u64,
        /// The files it stands for: 1, or more for a stack.
        count: u32,
        /// One of the files of a stack that is fanned out.
        fanned: bool,
    },
}

/// An item to place.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Entry {
    pub item: ItemIx,
    /// Its row in the list's order (over all parts; a stack: of its first file).
    pub pos: Row,
    pub hidden: bool,
    pub zone: ZoneName,
    pub kind: EntryKind,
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
    /// Its row in the list's order (over all parts).
    pub pos: Row,
    /// Its size class (the pedestal's height).
    pub class: SizeClass,
    pub count: u32,
    pub fanned: bool,
}

/// A zone: the stretch of a level from where its group's first file stands up to the next zone (or the end).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Zone {
    pub x0: f32,
    pub name: ZoneName,
    /// The list row of the group's first file in the level (of a group continued from the part before: the part's
    /// first row).
    pub pos: Row,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Level {
    pub width: f32,
    pub terrain: Terrain,
    pub objects: Vec<Object>,
    pub houses: Vec<House>,
    /// The zones from the left; the first starts at 0.
    pub zones: Vec<Zone>,
    /// The secret areas (runs of hidden files).
    pub secrets: Vec<Span>,
}

impl Level {
    /// Lays out `entries` in their order; `before` is the zone of the file before them (`None` at the start), so a
    /// part that continues a group starts in its zone. The level's start belongs to the first zone.
    pub(crate) fn build(entries: &[Entry], before: Option<ZoneName>) -> Level {
        let first = Zone {
            x0: 0.0,
            name: before.unwrap_or(ZoneName::None),
            pos: entries.first().map_or(Row::FIRST, |e| e.pos),
        };
        let mut l = Level { zones: vec![first], ..Default::default() };
        let t = &mut l.terrain;
        t.push(START, GROUND, FloorKind::Ground, GROUND);
        let mut houses_end = START;
        let mut last = before;
        for e in entries {
            let pos = e.pos;
            let x = t.end();
            let (size, count, fanned) = match e.kind {
                EntryKind::House => {
                    let x0 = x.max(houses_end);
                    houses_end = x0 + HOUSE_W;
                    let x1 = houses_end;
                    l.houses.push(House { item: e.item, hidden: e.hidden, x0, x1, x: f32::midpoint(x0, x1), pos });
                    continue;
                }
                EntryKind::File { size, count, fanned } => (size, count, fanned),
            };
            let class = SizeClass::of(size);
            let y = GROUND - class.pedestal_height();
            if e.zone != ZoneName::None && last != Some(e.zone) {
                let zone = Zone { x0: x, name: e.zone, pos };
                match l.zones.as_mut_slice() {
                    // The first group of a level that starts fresh takes the level's start along.
                    [only] if only.name == ZoneName::None => *only = Zone { x0: 0.0, ..zone },
                    _ => l.zones.push(zone),
                }
            }
            last = Some(e.zone);
            t.push(FILE_W, y, FloorKind::Pedestal, GROUND);
            let f = t.floors()[t.floors().len() - 1];
            if e.hidden {
                match l.secrets.last_mut() {
                    Some(prev) if (prev.x1 - f.x0).abs() < 0.01 => prev.x1 = f.x1,
                    _ => l.secrets.push(Span { x0: f.x0, x1: f.x1 }),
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
                count,
                fanned,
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

    /// The object the character stands at: its slot holds `x` and it stands on the floor the feet are on.
    pub(crate) fn object_at(&self, x: f32, feet: f32) -> Option<ObjectIx> {
        let k = self.objects.partition_point(|o| o.x1 <= x);
        let o = self.objects.get(k)?;
        (o.x0 <= x && (o.y - feet).abs() < 0.35).then_some(ObjectIx(k))
    }

    /// The next object beyond `x` the way `facing` goes, at least `gap` tiles away (`None`: none is left that way).
    pub(crate) fn object_beyond(&self, x: f32, facing: Facing, gap: f32) -> Option<&Object> {
        match facing {
            Facing::Right => self.objects.iter().find(|o| o.x > x + gap),
            Facing::Left => self.objects.iter().rev().find(|o| o.x < x - gap),
        }
    }

    /// The house the character at `x` stands in front of.
    pub(crate) fn house_at(&self, x: f32) -> Option<HouseIx> {
        let k = self.houses.partition_point(|h| h.x1 <= x);
        self.houses.get(k).filter(|h| h.x0 <= x).map(|_| HouseIx(k))
    }

    /// Object `ix`; `None` when the level was built anew with fewer objects since `ix` was found.
    pub(crate) fn object(&self, ix: ObjectIx) -> Option<&Object> {
        self.objects.get(ix.0)
    }

    /// House `ix`; `None` when the level was built anew with fewer houses since `ix` was found.
    pub(crate) fn house(&self, ix: HouseIx) -> Option<&House> {
        self.houses.get(ix.0)
    }

    /// The objects from the left, each with its place.
    pub(crate) fn objects_by_ix(&self) -> impl DoubleEndedIterator<Item = (ObjectIx, &Object)> {
        self.objects.iter().enumerate().map(|(k, o)| (ObjectIx(k), o))
    }

    /// The houses from the left, each with its place.
    pub(crate) fn houses_by_ix(&self) -> impl DoubleEndedIterator<Item = (HouseIx, &House)> {
        self.houses.iter().enumerate().map(|(k, h)| (HouseIx(k), h))
    }

    /// The zone (counted from the left) at `x`.
    pub(crate) fn zone_at(&self, x: f32) -> usize {
        self.zones.partition_point(|z| z.x0 <= x).saturating_sub(1)
    }

    /// The zones from the left, each with where it ends.
    pub(crate) fn zone_spans(&self) -> impl Iterator<Item = (&Zone, Span)> {
        let ends = self.zones.iter().skip(1).map(|z| z.x0).chain([self.width]);
        self.zones.iter().zip(ends).map(|(z, x1)| (z, Span { x0: z.x0, x1 }))
    }
}

/// An object of the level it was found in.
impl Index<ObjectIx> for Level {
    type Output = Object;

    fn index(&self, ix: ObjectIx) -> &Object {
        &self.objects[ix.0]
    }
}
