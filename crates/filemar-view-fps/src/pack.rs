//! The inventory: files picked up (references, not copies) and dropped in another room – copied, or with Shift
//! moved, both undoable jobs – or let go.

use super::hud::FpsHud;
use filemar_fs::listing::ItemIx;
use filemar_fs::path::ItemLocation;
use filemar_fs::path::Place;
use filemar_fs::transfer::{OpKind, TransferMode};
use filemar_i18n::{t, tn};
use filemar_view::view_cx::{ViewEvent, ViewMut};

/// The carried files, and whether some come from a folder they cannot be moved out of (an archive): those are only
/// copied.
#[derive(Default)]
pub(crate) struct Pack {
    pub(crate) inventory: Vec<ItemLocation>,
    from_read_only: bool,
}

impl Pack {
    /// Picks the aimed item up (all tagged items when it is tagged); aiming at nothing drops the inventory here by
    /// `mode`.
    pub(crate) fn pick_up(
        &mut self,
        vcx: &mut ViewMut<'_>,
        aimed: Option<ItemIx>,
        mode: TransferMode,
        hud: &mut FpsHud,
    ) {
        match aimed {
            Some(item) if vcx.core.sel().is_selected(item) => {
                self.take(vcx, vcx.core.sel().in_order(vcx.core.shown().view()).collect(), hud)
            }
            Some(item) => self.take(vcx, vec![item], hud),
            None if !self.inventory.is_empty() => self.drop(vcx, mode, hud),
            None => hud.toast(vcx, t("fps.nothing_to_pick_up").to_owned()),
        }
        vcx.notify();
    }

    /// Picks up the selection, or the aimed item without one (the command, also from the context menu).
    pub(crate) fn take_selection(&mut self, vcx: &mut ViewMut<'_>, aimed: Option<ItemIx>, hud: &mut FpsHud) {
        let items: Vec<ItemIx> = vcx.core.sel().in_order(vcx.core.shown().view()).collect();
        match aimed {
            Some(item) if items.is_empty() => self.take(vcx, vec![item], hud),
            _ => self.take(vcx, items, hud),
        }
        vcx.notify();
    }

    fn take(&mut self, vcx: &mut ViewMut<'_>, items: Vec<ItemIx>, hud: &mut FpsHud) {
        let mut taken = 0;
        for file in items.into_iter().filter_map(|item| vcx.item_location(item)) {
            if !self.inventory.contains(&file) {
                self.inventory.push(file);
                taken += 1;
            }
        }
        if !vcx.core.place_is(Place::items_removable) {
            self.from_read_only = true;
        }
        hud.toast(vcx, tn!("fps.picked_up", taken, taken));
    }

    /// Drops the inventory into the shown folder: copies it, or moves it.
    pub(crate) fn drop(&mut self, vcx: &mut ViewMut<'_>, mode: TransferMode, hud: &mut FpsHud) {
        if self.inventory.is_empty() {
            return;
        }
        let Some(target) = vcx.core.place().filter(|p| p.takes_items()).cloned() else {
            hud.toast(vcx, t("fps.cannot_drop_here").to_owned());
            return vcx.notify();
        };
        let sources = std::mem::take(&mut self.inventory);
        let n = sources.len();
        let read_only = std::mem::take(&mut self.from_read_only);
        let kind = OpKind::from(mode);
        vcx.emit(ViewEvent::Transfer { kind, sources, read_only, target });
        hud.toast(
            vcx,
            match mode {
                TransferMode::Copy => tn!("fps.dropped_copy", n, n),
                TransferMode::Move => tn!("fps.dropped_move", n, n),
            },
        );
        vcx.notify();
    }

    /// Empties the inventory (nothing happens to the files).
    pub(crate) fn empty(&mut self, vcx: &mut ViewMut<'_>, hud: &mut FpsHud) {
        self.inventory.clear();
        self.from_read_only = false;
        hud.toast(vcx, t("fps.inventory_emptied").to_owned());
        vcx.notify();
    }
}
