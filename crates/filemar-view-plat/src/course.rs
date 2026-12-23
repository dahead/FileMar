//! The level and where the character is in it: the level of the shown part, what it was built for, the folder it
//! shows and the items the character stands at or in front of. It answers where an item stands in the level and
//! which item the character's place means; building it is in [`super::stacks`].

use super::stacks::Stacks;
use crate::model::{Bells, Ground, HouseIx, Level, ObjectIx, PartIx, Span, Spot};
use filemar_fs::listing::{ItemIx, Row};
use filemar_fs::path::Place;
use filemar_view::built::ViewStamp;
use filemar_view::core::ItemRef;
use filemar_view::view_cx::{ViewMut, ViewRead};

/// What the level was built for: the shown items, the content's version, the part and the cleanup mode.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct BuiltFor {
    pub(crate) view: ViewStamp,
    pub(crate) content: u64,
    pub(crate) part: PartIx,
    pub(crate) cleanup: bool,
}

/// Where the character stands relative to the files and houses: the list row of the nearest one at or left of it
/// and how far right of that one's middle (a rebuilt level puts the character there again).
#[derive(Clone, Copy)]
pub(crate) struct Anchor {
    pub(crate) pos: Row,
    pub(crate) dx: f32,
}

/// The level and what it was built for: the level, the part shown, what it was built for, the folder it shows
/// (another one starts the character at the left end), the folder just left upwards (the character arrives at its
/// door once it is in the level), the item the character starts at when the view is switched on (the list's cursor),
/// the seed and whether it lies on the surface or in a cave, the object the character stands at and the house it
/// stands in front of, and whether the bells over the files are shown.
#[derive(Default)]
pub(crate) struct Course {
    pub(crate) level: Level,
    pub(crate) part: PartIx,
    pub(crate) built: Option<BuiltFor>,
    pub(crate) folder: Option<Place>,
    pub(crate) came_from: Option<Place>,
    pub(crate) start_at: Option<ItemRef>,
    pub(crate) seed: u32,
    pub(crate) ground: Ground,
    pub(crate) at: Option<ObjectIx>,
    pub(crate) house: Option<HouseIx>,
    pub(crate) bells: Bells,
}

impl Course {
    /// Where the character (at `x`) stands relative to the files and houses.
    pub(crate) fn anchor(&self, x: f32) -> Option<Anchor> {
        let l = &self.level;
        let at = |pos: Row, middle: f32| Anchor { pos, dx: x - middle };
        let file = l.objects.iter().rev().find(|o| o.spot.x <= x).map(|o| at(o.pos, o.spot.x));
        let house = l.houses.iter().rev().find(|h| h.spot.x <= x).map(|h| at(h.pos, h.spot.x));
        match (file, house) {
            // The nearer one: the one the character is less far right of.
            (Some(f), Some(h)) => Some(if f.dx <= h.dx { f } else { h }),
            (f, h) => f.or(h),
        }
    }

    /// The list row the character arrives at, once the folder is listed: the folder it came up from (found by its
    /// name among the shown items, which are all the list knows of it), or the list's cursor when the view was
    /// switched on.
    pub(crate) fn arrival(&mut self, vcx: &mut ViewMut<'_>) -> Option<Row> {
        if vcx.is_loading() {
            return None;
        }
        let view = vcx.core.shown().view();
        if let Some(r) = self.start_at.take() {
            let item = vcx.core.content().resolve(r)?;
            return filemar_fs::listing::row_of(view, item);
        }
        let from = self.came_from.take()?;
        let name = from.name()?;
        view.iter().position(|&i| vcx.core.listing().os_name(i) == name).map(Row::new)
    }

    /// Where the character stands at the item in list row `pos` of the shown part: at its file (or its stack, by
    /// `stacks`), or in front of its house.
    pub(crate) fn spot(&self, vcx: &ViewRead<'_>, pos: Row, stacks: Option<&Stacks>) -> Option<Spot> {
        let l = self.level_items(vcx)?;
        let item = pos.item(vcx.core.shown().view())?;
        let front = stacks.and_then(|s| s.stack_of(item)).map_or(item, |stack| stack.front);
        let file = l.objects.iter().find(|o| o.pos == pos || o.item == front).map(|o| o.spot);
        file.or_else(|| l.houses.iter().find(|h| h.pos == pos).map(|h| h.spot))
    }

    /// Where the character stands at the file (or stack) or house of list item `item`.
    pub(crate) fn item_spot(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<Spot> {
        let l = self.level_items(vcx)?;
        let file = l.objects.iter().find(|o| o.item == item).map(|o| o.spot);
        file.or_else(|| l.houses.iter().find(|h| h.item == item).map(|h| h.spot))
    }

    /// The level for what reads its files' and houses' list items: only while it was built for the items shown
    /// now, `None` between a change of the list and the next paint (its geometry stays usable).
    pub(crate) fn level_items(&self, vcx: &ViewRead<'_>) -> Option<&Level> {
        self.built.is_some_and(|b| b.view == vcx.core.view_stamp()).then_some(&self.level)
    }

    /// Whether the level was built in the cleanup mode (problem files show as critters).
    pub(crate) fn cleanup(&self) -> bool {
        self.built.is_some_and(|b| b.cleanup)
    }

    /// The list item the character stands at.
    pub(crate) fn at_item(&self, vcx: &ViewRead<'_>) -> Option<ItemIx> {
        self.at.and_then(|k| self.level_items(vcx)?.object(k)).map(|o| o.item)
    }

    /// The folder (list item) of the house the character stands in front of.
    pub(crate) fn house_item(&self, vcx: &ViewRead<'_>) -> Option<ItemIx> {
        self.house.and_then(|k| self.level_items(vcx)?.house(k)).map(|h| h.item)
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
    pub(crate) fn fanned_range(&self) -> Option<Span> {
        let objects = &self.level.objects;
        let first = objects.iter().find(|o| o.fanned)?;
        let last = objects.iter().rfind(|o| o.fanned)?;
        Some(Span { x0: first.x0, x1: last.x1 })
    }

    /// How many items into the shown part the character (at `x`) is, by the files and houses left of it.
    pub(crate) fn progress_in_part(&self, x: f32) -> f32 {
        let l = &self.level;
        (l.objects.partition_point(|o| o.spot.x < x) + l.houses.partition_point(|h| h.spot.x < x)) as f32
    }
}
