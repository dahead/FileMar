//! The backpack: carried references to files (nothing is copied while they are carried), picked up where the
//! character stands or from the selection, and dropped as an undoable copy (with Shift a move) into the house the
//! character stands in front of without entering it, or into the shown folder when no house is there. Throwing the
//! carried files away is in [`super::trash`].

use filemar_fs::listing::ItemIx;
use filemar_fs::path::ItemLocation;
use filemar_fs::path::Place;
use filemar_fs::transfer::OpKind;
use filemar_i18n::t;
use filemar_i18n::{tf, tn};
use filemar_view::view_cmd::UNDO;
use filemar_view::view_cx::ViewEvent;
use filemar_view::view_cx::{ViewMut, ViewRead};
use gpui::App;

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

    /// Empties the backpack into `house` (the folder item in front and whether it is locked), else into the shown
    /// folder: copies its files, or moves them. Returns the message: what was done, naming the shortcut that undoes
    /// it (`Ok`), or why nothing was (`Err`).
    pub(crate) fn drop(
        &mut self,
        vcx: &mut ViewMut<'_>,
        house: Option<(ItemIx, bool)>,
        moving: bool,
        cx: &App,
    ) -> Result<String, String> {
        if self.carried.is_empty() {
            return Err(t("plat.backpack_empty").to_owned());
        }
        if !vcx.core.place_is(Place::takes_items) {
            return Err(t("plat.cannot_drop_here").to_owned());
        }
        let (target, into): (Option<Place>, Option<String>) = match house {
            Some((item, true)) => return Err(tf!("plat.locked_gate", vcx.display_name(item))),
            Some((item, false)) => (vcx.item_place(item), Some(vcx.display_name(item).to_owned())),
            None => (vcx.core.place().cloned(), None),
        };
        let Some(target) = target else { return Err(t("plat.cannot_drop_here").to_owned()) };
        let sources = std::mem::take(&mut self.carried);
        let n = sources.len();
        let kind = if moving { OpKind::Move } else { OpKind::Copy };
        let read_only = std::mem::take(&mut self.from_read_only);
        vcx.emit(ViewEvent::Transfer { kind, sources, read_only, target });
        let done = match (into, moving) {
            (Some(name), false) => tn!("plat.dropped_into_copy", n, n, name),
            (Some(name), true) => tn!("plat.dropped_into_move", n, n, name),
            (None, false) => tn!("plat.dropped_copy", n, n),
            (None, true) => tn!("plat.dropped_move", n, n),
        };
        Ok(with_undo(done, vcx, cx))
    }

    /// Empties the backpack (nothing happens to the files).
    pub(crate) fn empty(&mut self) {
        self.carried.clear();
        self.from_read_only = false;
    }
}

/// `done` with the shortcut that undoes it.
pub(super) fn with_undo(done: String, vcx: &ViewMut<'_>, cx: &App) -> String {
    match vcx.host().shortcut_label(UNDO, cx) {
        Some(keys) => format!("{done}  ·  {}", tf!("plat.undo_with", keys)),
        None => done,
    }
}
