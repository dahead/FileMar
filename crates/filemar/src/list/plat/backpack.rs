//! The backpack: carried references to files (nothing is copied while they are carried), picked up where the
//! character stands or from the selection, and dropped as an undoable copy (with Shift a move) into the house the
//! character stands in front of without entering it, or into the shown folder when no house is there.

use super::super::{FileList, ListEvent};
use super::Plat;
use super::render::Pic;
use crate::commands::Cmd;
use crate::list::view_cx::ViewMut;
use filemar_fs::listing::ItemIx;
use filemar_fs::transfer::OpKind;
use filemar_i18n::t;
use filemar_i18n::{tf, tn};
use gpui::Context;
use std::path::PathBuf;

impl Plat {
    /// Puts the item stood at into the backpack (all tagged items when it is tagged); at no item the backpack is
    /// dropped (copy, or move).
    pub(super) fn pick_up(&mut self, vcx: &mut ViewMut<'_>, moving: bool, cx: &mut Context<FileList>) {
        match self.at_item(&vcx.read()) {
            Some(item) if vcx.core.sel().is_selected(item) => {
                self.take(vcx, vcx.core.sel().in_order(vcx.core.shown().view()).collect(), cx)
            }
            Some(item) => self.take(vcx, self.members(&vcx.read(), item), cx),
            None if !self.pack.carried.is_empty() => self.drop(vcx, moving, cx),
            None => self.toast(t("plat.nothing_to_pick_up").to_owned(), cx),
        }
        cx.notify();
    }

    /// Puts the selection into the backpack (the command, also from the context menu).
    pub(super) fn take_selection(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        let items: Vec<ItemIx> = vcx.core.sel().in_order(vcx.core.shown().view()).collect();
        match self.focus_item(&vcx.read()) {
            Some(item) if items.is_empty() => self.take(vcx, self.members(&vcx.read(), item), cx),
            _ => self.take(vcx, items, cx),
        }
    }

    fn take(&mut self, vcx: &mut ViewMut<'_>, items: Vec<ItemIx>, cx: &mut Context<FileList>) {
        let mut taken = 0;
        for item in items {
            let path = vcx.item_path(item);
            if !self.pack.carried.contains(&path) {
                self.pack.carried.push(path);
                taken += 1;
            }
        }
        if !vcx.core.place().kind().items_removable() {
            self.pack.from_read_only = true;
        }
        self.player.pose = Some((crate::anim::now(), false));
        self.toast(tn!("plat.picked_up", taken, taken), cx);
    }

    /// Empties the backpack into the house in front (its subfolder), else into the shown folder: copies its files,
    /// or moves them. The toast names the shortcut that undoes it.
    pub(super) fn drop(&mut self, vcx: &mut ViewMut<'_>, moving: bool, cx: &mut Context<FileList>) {
        if self.pack.carried.is_empty() {
            self.toast(t("plat.backpack_empty").to_owned(), cx);
            return cx.notify();
        }
        let house = self.house_item(&vcx.read());
        if !vcx.core.place().kind().takes_items() {
            self.toast(t("plat.cannot_drop_here").to_owned(), cx);
            return cx.notify();
        }
        let (target, into): (PathBuf, Option<String>) = match house {
            Some(item) if self.pic(&vcx.read(), item) == Pic::Gate => {
                let name = vcx.display_name(item).to_owned();
                self.toast(tf!("plat.locked_gate", name), cx);
                return cx.notify();
            }
            Some(item) => (vcx.item_path(item), Some(vcx.display_name(item).to_owned())),
            None => (vcx.core.folder().to_path_buf(), None),
        };
        let paths = std::mem::take(&mut self.pack.carried);
        let n = paths.len();
        let kind = if moving { OpKind::Move } else { OpKind::Copy };
        let read_only = std::mem::take(&mut self.pack.from_read_only);
        cx.emit(ListEvent::Transfer { kind, paths, read_only, target });
        let done = match (into, moving) {
            (Some(name), false) => tn!("plat.dropped_into_copy", n, n, name),
            (Some(name), true) => tn!("plat.dropped_into_move", n, n, name),
            (None, false) => tn!("plat.dropped_copy", n, n),
            (None, true) => tn!("plat.dropped_move", n, n),
        };
        let text = match crate::commands::keymap::shortcut_label(Cmd::Undo, cx) {
            Some(keys) => format!("{done}  ·  {}", tf!("plat.undo_with", keys)),
            None => done,
        };
        self.player.pose = Some((crate::anim::now(), false));
        self.toast(text, cx);
        cx.notify();
    }

    /// Empties the backpack (nothing happens to the files).
    pub(super) fn empty_backpack(&mut self, cx: &mut Context<FileList>) {
        self.pack.carried.clear();
        self.pack.from_read_only = false;
        self.toast(t("plat.backpack_emptied").to_owned(), cx);
        cx.notify();
    }
}
