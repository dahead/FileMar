//! The inventory: files picked up (references, not copies) and dropped in another room – copied, or with Shift
//! moved, both undoable jobs – or let go.

use super::hud::FpsHud;
use filemar_core::keys::{Key, KeyboardShortcut};
use filemar_fs::listing::ItemIx;
use filemar_fs::transfer::TransferMode;
use filemar_i18n::{t, tn};
use filemar_ui_base::keys::keyboard;
use filemar_view::explore::carried::Carried;
use filemar_view::view_cx::ViewMut;

/// The carried files.
#[derive(Default)]
pub(crate) struct Pack {
    pub(crate) inventory: Carried,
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
        let taken = self.inventory.take(vcx, items);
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
        let n = self.inventory.drop_into(vcx, mode, target);
        let undo = KeyboardShortcut::new(keyboard().command(), Key::Z).label(keyboard());
        hud.toast(
            vcx,
            match mode {
                TransferMode::Copy => tn!("fps.dropped_copy", n, n, undo),
                TransferMode::Move => tn!("fps.dropped_move", n, n, undo),
            },
        );
        vcx.notify();
    }

    /// Empties the inventory (nothing happens to the files).
    pub(crate) fn empty(&mut self, vcx: &mut ViewMut<'_>, hud: &mut FpsHud) {
        self.inventory.clear();
        hud.toast(vcx, t("fps.inventory_emptied").to_owned());
        vcx.notify();
    }
}
