//! The backpack: carried references to files (nothing is copied while they are carried), picked up where the
//! character stands or from the selection, and dropped as an undoable copy (with Shift a move) into the house the
//! character stands in front of without entering it, or into the shown folder when no house is there. Throwing the
//! carried files away is in [`super::trash`].

use filemar_fs::listing::ItemIx;
use filemar_fs::path::Place;
use filemar_fs::path::{ItemAccess, ItemLocation};
use filemar_fs::transfer::TransferMode;
use filemar_view::view_cx::ViewEvent;
use filemar_view::view_cx::{ViewMut, ViewRead};

/// Whether the house in front takes files: a locked gate does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HouseKind {
    Open,
    Locked,
}

/// What emptying the backpack did: how many files went, into which house (its name; `None`: the shown folder), as
/// a copy or a move. Worded by the HUD.
pub(crate) struct Dropped {
    pub(crate) count: usize,
    pub(crate) into: Option<String>,
    pub(crate) mode: TransferMode,
}

/// Why the backpack was not emptied. Worded by the HUD.
pub(crate) enum DropRefusal {
    Empty,
    /// The shown folder (or the house's place) takes no files.
    NotHere,
    /// The house in front (its name) is a locked gate.
    Locked(String),
}

/// The carried files (references, not copies), whether some come from a folder they cannot be moved out of (an
/// archive: they are only copied), and the worker checking files to throw away.
#[derive(Default)]
pub(crate) struct Backpack {
    pub(crate) carried: Vec<ItemLocation>,
    pub(crate) from_read_only: bool,
    pub(crate) discarding: Option<filemar_fs::control::Control>,
}

impl Backpack {
    /// Whether the view carries files (the backpack is not empty).
    pub(crate) fn carries(&self, vcx: &ViewRead<'_>) -> bool {
        vcx.core.mode() == crate::MODE && !self.carried.is_empty()
    }

    /// Puts `items` into the backpack; returns how many were not in it yet.
    pub(crate) fn take(&mut self, vcx: &ViewMut<'_>, items: Vec<ItemIx>) -> usize {
        let mut taken = 0;
        for file in items.into_iter().filter_map(|item| vcx.item_location(item)) {
            if !self.carried.contains(&file) {
                self.carried.push(file);
                taken += 1;
            }
        }
        if !vcx.core.place_is(Place::items_removable) {
            self.from_read_only = true;
        }
        taken
    }

    /// Empties the backpack into `house` (the folder item in front and its kind), else into the shown folder:
    /// copies its files, or moves them. Returns what was done, or why nothing was.
    pub(crate) fn drop(
        &mut self,
        vcx: &mut ViewMut<'_>,
        house: Option<(ItemIx, HouseKind)>,
        moving: bool,
    ) -> Result<Dropped, DropRefusal> {
        if self.carried.is_empty() {
            return Err(DropRefusal::Empty);
        }
        if !vcx.core.place_is(Place::takes_items) {
            return Err(DropRefusal::NotHere);
        }
        let (target, into): (Option<Place>, Option<String>) = match house {
            Some((item, HouseKind::Locked)) => return Err(DropRefusal::Locked(vcx.display_name(item).to_owned())),
            Some((item, HouseKind::Open)) => (vcx.item_place(item), Some(vcx.display_name(item).to_owned())),
            None => (vcx.core.place().cloned(), None),
        };
        let Some(target) = target else { return Err(DropRefusal::NotHere) };
        let sources = std::mem::take(&mut self.carried);
        let count = sources.len();
        let mode = if moving { TransferMode::Move } else { TransferMode::Copy };
        let access = ItemAccess::removable_if(!std::mem::take(&mut self.from_read_only));
        vcx.emit(ViewEvent::Transfer { mode, sources, access, target });
        Ok(Dropped { count, into, mode })
    }

    /// Empties the backpack (nothing happens to the files).
    pub(crate) fn empty(&mut self) {
        self.carried.clear();
        self.from_read_only = false;
    }
}
