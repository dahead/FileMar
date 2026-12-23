//! The level and where the character is in it: the level of the shown part, what it was built for, the folder it
//! shows and the item the character stands at. It answers where an item stands in the level and
//! which item the character's place means; building it is in [`super::stacks`].

use super::stacks::Stacks;
use crate::model::{Arrangement, Ground, Level, PartIx, Spot, Target};
use filemar_fs::listing::{ItemIx, Row};
use filemar_fs::path::Place;
use filemar_view::built::ViewStamp;
use filemar_view::core::{ItemRef, NamedRef};
use filemar_view::view_cx::{ViewMut, ViewRead};

/// What the level was built for: the shown items, the content's version, the part, the cleanup mode and how the items
/// are arranged.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct BuiltFor {
    pub(crate) view: ViewStamp,
    pub(crate) content: u64,
    pub(crate) part: PartIx,
    pub(crate) cleanup: bool,
    pub(crate) arrangement: Arrangement,
}

/// The item the character stands (or stood last) at and where that is: a level laid out anew takes the character
/// along to the item's new place.
#[derive(Clone, Copy)]
pub(crate) struct Stand {
    pub(crate) item: NamedRef,
    pub(crate) spot: Spot,
}

/// The level and what it was built for: the level, the part shown, what it was built for, the folder it shows
/// (another one starts the character at the left end), the folder just left upwards (the character comes out of
/// its opening once it is in the level), the item the character starts at when the view is switched on (the list's cursor),
/// the seed and whether it lies on the surface or in a cave, what the character stands at (as a target of this level,
/// and as an item that outlasts it), and how the items are arranged.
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
    pub(crate) at: Option<Target>,
    pub(crate) stand: Option<Stand>,
    pub(crate) arrangement: Arrangement,
}

impl Course {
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
    /// `stacks`) or its opening.
    pub(crate) fn spot(&self, vcx: &ViewRead<'_>, pos: Row, stacks: Option<&Stacks>) -> Option<Spot> {
        let l = self.level_items(vcx)?;
        let item = pos.item(vcx.core.shown().view())?;
        let front = stacks.and_then(|s| s.stack_of(item)).map_or(item, |stack| stack.front);
        l.targets().find(|t| t.pos == pos || t.item == front).map(|t| t.spot)
    }

    /// Where the character stands at the file (or stack) or opening of list item `item`.
    pub(crate) fn item_spot(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<Spot> {
        self.level_items(vcx)?.targets().find(|t| t.item == item).map(|t| t.spot)
    }

    /// The level for what reads its files' and folders' list items: only while it was built for the items shown
    /// now, `None` between a change of the list and the next paint (its geometry stays usable).
    pub(crate) fn level_items(&self, vcx: &ViewRead<'_>) -> Option<&Level> {
        self.built.is_some_and(|b| b.view == vcx.core.view_stamp()).then_some(&self.level)
    }

    /// Whether the level was built in the cleanup mode (problem files show as critters).
    pub(crate) fn cleanup(&self) -> bool {
        self.built.is_some_and(|b| b.cleanup)
    }

    /// The list item the character stands at: the highlighted target.
    pub(crate) fn focus_item(&self, vcx: &ViewRead<'_>) -> Option<ItemIx> {
        Some(self.level_items(vcx)?.placed(self.at?)?.item)
    }

    /// The folder (list item) whose opening the character stands at.
    pub(crate) fn folder_item(&self, vcx: &ViewRead<'_>) -> Option<ItemIx> {
        self.focus_item(vcx).filter(|&i| vcx.core.listing().item(i).is_dir())
    }

    /// The list row the character is at or nearest to.
    pub(crate) fn row_at(&self, spot: Spot) -> Row {
        let at = self.at.and_then(|at| self.level.placed(at)).or_else(|| self.level.nearest(spot));
        at.map_or(self.part.first_row(), |t| t.pos)
    }
}
