//! The level and where the character is in it: the level of the shown part, what it was built for, the folder it
//! shows and the items the character stands at or in front of. It answers where an item stands in the level and
//! which item the character's place means; building it is in [`super::stacks`].

use super::stacks::Stacks;
use crate::model::{Ground, Level};
use filemar_fs::listing::ItemIx;
use filemar_fs::path::Place;
use filemar_view::built::ViewStamp;
use filemar_view::core::ItemRef;
use filemar_view::view_cx::{ViewMut, ViewRead};

/// What the level was built for: load generation, view version, content version, part, cleanup mode.
pub(crate) type BuiltFor = (ViewStamp, u64, usize, bool);

/// The level and what it was built for: the level, the part shown, what it was built for, the folder it shows
/// (another one starts the character at the left end), the folder just left upwards (the character arrives at its
/// door once it is in the level), the item the character starts at when the view is switched on (the list's cursor),
/// the seed and whether it lies on the surface or in a cave, and the object the character stands at and the house it stands in front of.
#[derive(Default)]
pub(crate) struct Course {
    pub(crate) level: Level,
    pub(crate) part: usize,
    pub(crate) built: Option<BuiltFor>,
    pub(crate) folder: Option<Place>,
    pub(crate) came_from: Option<Place>,
    pub(crate) start_at: Option<ItemRef>,
    pub(crate) seed: u32,
    pub(crate) ground: Ground,
    pub(crate) at: Option<usize>,
    pub(crate) house: Option<usize>,
}

impl Course {
    /// Where the character (at `x`) stands relative to the files and houses: the list position of the nearest one at
    /// or left of it and how far right of that one's middle (a rebuilt level puts it there again).
    pub(crate) fn anchor(&self, x: f32) -> Option<(usize, f32)> {
        let l = &self.level;
        let file = l.objects.iter().rev().find(|o| o.x <= x).map(|o| (o.pos, o.x));
        let house = l.houses.iter().rev().find(|h| h.x <= x).map(|h| (h.pos, h.x));
        let (pos, at) = match (file, house) {
            (Some(f), Some(h)) => {
                if f.1 >= h.1 {
                    f
                } else {
                    h
                }
            }
            (f, h) => f.or(h)?,
        };
        Some((pos, x - at))
    }

    /// The list position the character arrives at, once the folder is listed: the folder it came up from, or the
    /// list's cursor when the view was switched on.
    pub(crate) fn arrival(&mut self, vcx: &mut ViewMut<'_>) -> Option<usize> {
        if vcx.is_loading() {
            return None;
        }
        if let Some(r) = self.start_at.take() {
            let item = vcx.core.content().resolve(r)?;
            return vcx.core.shown().view().iter().position(|&i| i == item);
        }
        let from = self.came_from.take()?;
        let name = from.name()?;
        vcx.core.shown().view().iter().position(|&i| vcx.core.listing().os_name(i) == name)
    }

    /// The x where the character stands at the item at list position `pos` of the shown part: its file's (or its
    /// stack's, by `stacks`) middle, or its house's.
    pub(crate) fn spot(&self, vcx: &ViewRead<'_>, pos: usize, stacks: Option<&Stacks>) -> Option<f32> {
        let l = self.level_items(vcx)?;
        let item = *vcx.core.shown().view().get(pos)?;
        let front = stacks.and_then(|s| s.stack_of.get(&item)).copied().unwrap_or(item);
        let file = l.objects.iter().find(|o| o.pos == pos || o.item == front).map(|o| o.x);
        file.or_else(|| l.houses.iter().find(|h| h.pos == pos).map(|h| h.x))
    }

    /// Where the file (or stack) or house of list item `item` stands in the level (tiles).
    pub(crate) fn item_x(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<f32> {
        let l = self.level_items(vcx)?;
        let file = l.objects.iter().find(|o| o.item == item).map(|o| o.x);
        file.or_else(|| l.houses.iter().find(|h| h.item == item).map(|h| h.x))
    }

    /// The level for what reads its files' and houses' list items: only while it was built for the items shown
    /// now, `None` between a change of the list and the next paint (its geometry stays usable).
    pub(crate) fn level_items(&self, vcx: &ViewRead<'_>) -> Option<&Level> {
        self.built.is_some_and(|b| b.0 == vcx.core.view_stamp()).then_some(&self.level)
    }

    /// The list item the character stands at.
    pub(crate) fn at_item(&self, vcx: &ViewRead<'_>) -> Option<ItemIx> {
        self.at.and_then(|k| self.level_items(vcx)?.objects.get(k)).map(|o| o.item)
    }

    /// The folder (list item) of the house the character stands in front of.
    pub(crate) fn house_item(&self, vcx: &ViewRead<'_>) -> Option<ItemIx> {
        self.house.and_then(|k| self.level_items(vcx)?.houses.get(k)).map(|h| h.item)
    }

    /// The highlighted target: the file the character stands at, else the house in front.
    pub(crate) fn focus_item(&self, vcx: &ViewRead<'_>) -> Option<ItemIx> {
        self.at_item(vcx).or_else(|| self.house_item(vcx))
    }

    /// Whether `item` is the file the character stands at or the house in front (a double click uses it at once).
    pub(crate) fn focus_aims(&self, vcx: &ViewRead<'_>, item: ItemIx) -> bool {
        self.at_item(vcx) == Some(item) || self.house_item(vcx) == Some(item)
    }

    /// The slots of the fanned-out stack's files (tiles).
    pub(crate) fn fanned_range(&self) -> Option<(f32, f32)> {
        let objects = &self.level.objects;
        let first = objects.iter().find(|o| o.fanned)?;
        let last = objects.iter().rfind(|o| o.fanned)?;
        Some((first.x0, last.x1))
    }

    /// How many items into the shown part the character (at `x`) is, by the files and houses left of it.
    pub(crate) fn progress_in_part(&self, x: f32) -> f32 {
        let l = &self.level;
        (l.objects.partition_point(|o| o.x < x) + l.houses.partition_point(|h| h.x < x)) as f32
    }
}
