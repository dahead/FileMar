//! The backpack: carried references to files (nothing is copied while they are carried), picked up where the
//! character stands or from the selection, and dropped as an undoable copy (with Shift a move) into the house the
//! character stands in front of without entering it, or into the shown folder when no house is there.

use super::super::{FileList, ListEvent};
use super::render::Pic;
use crate::commands::{Cmd, Command};
use filemar_core::file_ops::OpKind;
use filemar_core::i18n::t;
use filemar_core::{tf, tn};
use gpui::Context;
use std::path::PathBuf;

impl FileList {
    /// Puts the item stood at into the backpack (all tagged items when it is tagged); at no item the backpack is
    /// dropped (copy, or move).
    pub(super) fn plat_pick_up(&mut self, moving: bool, cx: &mut Context<Self>) {
        match self.plat_at_item() {
            Some(item) if self.core.sel.is_selected(item) => {
                self.plat_take(self.core.sel.in_order(&self.core.view).collect(), cx)
            }
            Some(item) => self.plat_take(self.plat_members(item), cx),
            None if !self.views.plat.backpack.is_empty() => self.plat_drop(moving, cx),
            None => self.plat_toast(t("plat.nothing_to_pick_up").to_owned(), cx),
        }
        cx.notify();
    }

    /// Puts the selection into the backpack (the command, also from the context menu).
    pub(super) fn plat_take_selection(&mut self, cx: &mut Context<Self>) {
        let items: Vec<u32> = self.core.sel.in_order(&self.core.view).collect();
        match self.plat_focus_item() {
            Some(item) if items.is_empty() => self.plat_take(self.plat_members(item), cx),
            _ => self.plat_take(items, cx),
        }
    }

    fn plat_take(&mut self, items: Vec<u32>, cx: &mut Context<Self>) {
        let mut taken = 0;
        for item in items {
            let path = self.item_path(item as usize);
            if !self.views.plat.backpack.contains(&path) {
                self.views.plat.backpack.push(path);
                taken += 1;
            }
        }
        if !self.items_removable() {
            self.views.plat.from_read_only = true;
        }
        self.views.plat.pose = Some((crate::anim::now(), false));
        self.plat_toast(tn!("plat.picked_up", taken, taken), cx);
    }

    /// Empties the backpack into the house in front (its subfolder), else into the shown folder: copies its files,
    /// or moves them. The toast names the shortcut that undoes it.
    pub(super) fn plat_drop(&mut self, moving: bool, cx: &mut Context<Self>) {
        if self.views.plat.backpack.is_empty() {
            self.plat_toast(t("plat.backpack_empty").to_owned(), cx);
            return cx.notify();
        }
        let house = self.plat_house_item();
        if self.is_read_only() || filemar_core::virtual_folder::is_virtual(&self.core.folder) {
            self.plat_toast(t("plat.cannot_drop_here").to_owned(), cx);
            return cx.notify();
        }
        let (target, into): (PathBuf, Option<String>) = match house {
            Some(item) if self.plat_pic(item) == Pic::Gate => {
                let name = self.display_name(item as usize).to_owned();
                self.plat_toast(tf!("plat.locked_gate", name), cx);
                return cx.notify();
            }
            Some(item) => (self.item_path(item as usize), Some(self.display_name(item as usize).to_owned())),
            None => (self.core.folder.clone(), None),
        };
        let paths = std::mem::take(&mut self.views.plat.backpack);
        let n = paths.len();
        let kind = if moving { OpKind::Move } else { OpKind::Copy };
        let read_only = std::mem::take(&mut self.views.plat.from_read_only);
        cx.emit(ListEvent::Transfer { kind, paths, read_only, target });
        let done = match (into, moving) {
            (Some(name), false) => tn!("plat.dropped_into_copy", n, n, name),
            (Some(name), true) => tn!("plat.dropped_into_move", n, n, name),
            (None, false) => tn!("plat.dropped_copy", n, n),
            (None, true) => tn!("plat.dropped_move", n, n),
        };
        let text = match Command::get(Cmd::Undo).shortcut_label() {
            Some(keys) => format!("{done}  ·  {}", tf!("plat.undo_with", keys)),
            None => done,
        };
        self.views.plat.pose = Some((crate::anim::now(), false));
        self.plat_toast(text, cx);
        cx.notify();
    }

    /// Empties the backpack (nothing happens to the files).
    pub(super) fn plat_empty_backpack(&mut self, cx: &mut Context<Self>) {
        self.views.plat.backpack.clear();
        self.views.plat.from_read_only = false;
        self.plat_toast(t("plat.backpack_emptied").to_owned(), cx);
        cx.notify();
    }
}
