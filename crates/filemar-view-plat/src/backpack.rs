//! The backpack: carried references to files (nothing is copied while they are carried), picked up where the
//! character stands or from the selection, and dropped as an undoable copy (with Shift a move) into the folder the
//! character stands at without entering it, or into the shown folder when it stands at none. Throwing the
//! carried files away is in [`super::trash`].

use crate::model::OpeningKind;
use filemar_fs::listing::ItemIx;
use filemar_fs::path::Place;
use filemar_fs::transfer::TransferMode;
use filemar_view::explore::carried::Carried;
use filemar_view::view_cx::{ViewMut, ViewRead};

/// What emptying the backpack did: how many files went, into which folder (its name; `None`: the shown folder), as
/// a copy or a move. Worded by the HUD.
pub(crate) struct Dropped {
    pub(crate) count: usize,
    pub(crate) into: Option<String>,
    pub(crate) mode: TransferMode,
}

/// Why the backpack was not emptied. Worded by the HUD.
pub(crate) enum DropRefusal {
    Empty,
    /// The shown folder (or the one stood at) takes no files.
    NotHere,
    /// The folder stood at (its name) has a grate before it.
    Locked(String),
}

/// The carried files and the worker checking files to throw away.
#[derive(Default)]
pub(crate) struct Backpack {
    pub(crate) carried: Carried,
    pub(crate) discarding: Option<filemar_fs::control::Control>,
}

impl Backpack {
    /// Whether the view carries files (the backpack is not empty).
    pub(crate) fn carries(&self, vcx: &ViewRead<'_>) -> bool {
        vcx.core.mode() == crate::MODE && !self.carried.is_empty()
    }

    /// Puts `items` into the backpack; returns how many were not in it yet.
    pub(crate) fn take(&mut self, vcx: &ViewMut<'_>, items: Vec<ItemIx>) -> usize {
        self.carried.take(vcx, items)
    }

    /// Empties the backpack into `folder` (the one stood at and its kind of opening), else into the shown folder:
    /// copies its files, or moves them. Returns what was done, or why nothing was.
    pub(crate) fn drop(
        &mut self,
        vcx: &mut ViewMut<'_>,
        folder: Option<(ItemIx, OpeningKind)>,
        mode: TransferMode,
    ) -> Result<Dropped, DropRefusal> {
        if self.carried.is_empty() {
            return Err(DropRefusal::Empty);
        }
        if !vcx.core.place_is(Place::takes_items) {
            return Err(DropRefusal::NotHere);
        }
        let (target, into): (Option<Place>, Option<String>) = match folder {
            Some((item, kind)) if !kind.takes_files() => {
                return Err(DropRefusal::Locked(vcx.display_name(item).to_owned()));
            }
            Some((item, _)) => (vcx.item_place(item), Some(vcx.display_name(item).to_owned())),
            None => (vcx.core.place().cloned(), None),
        };
        let Some(target) = target else { return Err(DropRefusal::NotHere) };
        let count = self.carried.drop_into(vcx, mode, target);
        Ok(Dropped { count, into, mode })
    }

    /// Empties the backpack (nothing happens to the files).
    pub(crate) fn empty(&mut self) {
        self.carried.clear();
    }
}
