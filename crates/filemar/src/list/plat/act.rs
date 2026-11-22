//! What the character does: a step of movement (keys or click-to-move, the parts of a large folder joined at their
//! ends), interacting (enter a door, open a file, take the way up or on; a locked gate tells why), tagging (the item
//! joins or leaves the selection, nothing else happens to it), the backpack (carried references, dropped in another
//! level as a copy, with Shift as a move – both undoable jobs), the context menu and leaving the view. Doors close
//! a short circle around the character before the next level, skipped with reduced motion.

use super::super::geom::V2;
use super::super::{FileList, ListEvent};
use super::render::Pic;
use super::{Overlay, Then};
use crate::theme::plat as tp;
use filemar_core::file_ops::OpKind;
use filemar_core::i18n::t;
use filemar_core::plat::body::Input;
use filemar_core::plat::level::{GROUND, WAY_REACH, WAY_UP_X};
use filemar_core::plat::settings::Action;
use filemar_core::{tf, tn};
use gpui::Context;

/// The bit of an action in the held and pressed masks.
pub(super) fn keys_bit(a: Action) -> u32 {
    1 << (Action::ALL.iter().position(|&x| x == a).unwrap_or(31) as u32)
}

impl FileList {
    /// Moves the character for the time since the last frame; returns whether the next frame moves on.
    pub(super) fn plat_step(&mut self, now: f64, cx: &mut Context<Self>) -> bool {
        if let Some((t0, _)) = &self.plat.transition {
            if ((now - t0) as f32) >= tp::IRIS
                && let Some((_, then)) = self.plat.transition.take()
            {
                self.plat.opened = Some(now);
                self.plat_then(then, cx);
            }
            self.plat.last = Some(now);
            return true;
        }
        let dt = self.plat.last.map_or(1.0 / 60.0, |t| ((now - t) as f32).clamp(0.0, tp::STEP_MAX));
        let (held, pressed) = (self.plat.held, self.plat.pressed);
        let on = |mask: u32, a: Action| mask & keys_bit(a) != 0;
        let dir = f32::from(u8::from(on(held, Action::Right))) - f32::from(u8::from(on(held, Action::Left)));
        let mut input = Input {
            dir,
            run: self.plat.run,
            jump_held: on(held, Action::Jump),
            jump_pressed: on(pressed, Action::Jump),
            drop: on(pressed, Action::Down),
        };
        self.plat.pressed = 0;
        if input.dir != 0.0 || input.jump_pressed || input.drop {
            self.plat.auto = None;
            self.plat.moved_once = true;
        } else if let Some(auto) = self.plat_auto_input(now) {
            input = auto;
        }
        let ev = self.plat.body.step(&self.plat.level, input, dt);
        if let Some(item) = self.plat.pending_use.take() {
            self.plat_use(item, cx);
        }
        let part = self.plat.part;
        if ev.edge > 0 && part + 1 < self.plat_parts() {
            self.plat_show_part(part + 1, false, cx);
        } else if ev.edge < 0 && part > 0 {
            self.plat_show_part(part - 1, true, cx);
        }
        let b = self.plat.body;
        let at = if b.grounded { self.plat.level.object_at(b.x, b.y) } else { self.plat.at };
        if at != self.plat.at {
            self.plat.at = at;
            if let Some(item) = self.plat_at_item() {
                self.sel.cursor = Some(item);
            }
        }
        let keys = keys_bit(Action::Left) | keys_bit(Action::Right) | keys_bit(Action::Jump);
        let moving = !b.resting() || self.plat.auto.is_some() || held & keys != 0;
        self.plat.last = moving.then_some(now);
        moving
    }

    /// What a closed door transition leads to.
    pub(super) fn plat_then(&mut self, then: Then, cx: &mut Context<Self>) {
        match then {
            Then::Enter(path) => self.navigate(path, cx),
            Then::Parent => {
                self.plat.came_from = Some(self.folder.clone());
                self.go_up(cx);
            }
        }
        cx.notify();
    }

    /// Interacts with what the character stands at: a way at either end, a door, a file.
    pub(super) fn plat_interact(&mut self, cx: &mut Context<Self>) {
        if self.plat.transition.is_some() {
            return;
        }
        let b = self.plat.body;
        self.plat.pose = Some((crate::anim::now(), false));
        if b.grounded && b.y >= GROUND - 0.01 {
            let part = self.plat.part;
            if (b.x - WAY_UP_X).abs() < WAY_REACH {
                if part > 0 {
                    self.plat_show_part(part - 1, true, cx);
                } else {
                    self.plat_parent(cx);
                }
                return cx.notify();
            }
            if (b.x - self.plat.level.way_on_x()).abs() < WAY_REACH {
                if part + 1 < self.plat_parts() {
                    self.plat_show_part(part + 1, false, cx);
                } else if let Some(next) = self.plat_next_folder() {
                    self.plat_go(Then::Enter(next), cx);
                } else {
                    self.plat_toast(t("plat.end_of_level").to_owned(), cx);
                }
                return cx.notify();
            }
        }
        match self.plat_at_item() {
            Some(item) => self.plat_use(item, cx),
            None => self.plat_toast(t("plat.nothing_here").to_owned(), cx),
        }
        cx.notify();
    }

    /// Enters item `item`'s door or opens the file (an archive opens like a folder).
    pub(super) fn plat_use(&mut self, item: u32, cx: &mut Context<Self>) {
        let path = self.item_path(item as usize);
        let name = self.display_name(item as usize).to_owned();
        match self.plat_pic(item) {
            Pic::Gate => self.plat_toast(tf!("plat.locked_gate", name), cx),
            Pic::Loop => {
                self.plat_toast(tf!("plat.loop_portal", name), cx);
                self.plat_go(Then::Enter(path), cx);
            }
            Pic::Door | Pic::Portal => self.plat_go(Then::Enter(path), cx),
            Pic::File(_) | Pic::Critter(_) => {
                let archive = crate::archive::is_archive_name(self.listing.name(item as usize)) && !self.is_remote();
                if archive {
                    return self.plat_go(Then::Enter(path), cx);
                }
                if self.has_local_items() {
                    cx.emit(ListEvent::Opened(vec![path.clone()]));
                }
                self.open_files(vec![path]);
                self.plat_toast(tf!("plat.opening", name), cx);
            }
        }
    }

    /// Up to the parent folder.
    pub(super) fn plat_parent(&mut self, cx: &mut Context<Self>) {
        if filemar_core::virtual_folder::parent(&self.folder, true).is_none() {
            self.plat_toast(t("plat.top_level").to_owned(), cx);
            return cx.notify();
        }
        self.plat_go(Then::Parent, cx);
    }

    /// Toggles the item the character stands at in the selection.
    pub(super) fn plat_tag(&mut self, cx: &mut Context<Self>) {
        match self.plat_at_item() {
            Some(item) => {
                self.sel.toggle(item);
                self.sel.cursor = Some(item);
                self.plat.pose = Some((crate::anim::now(), true));
            }
            None => self.plat_toast(t("plat.nothing_to_tag").to_owned(), cx),
        }
        cx.notify();
    }

    /// Puts the item stood at into the backpack (all tagged items when it is tagged); at no item the backpack is
    /// emptied here (copy, or move).
    pub(super) fn plat_pick_up(&mut self, moving: bool, cx: &mut Context<Self>) {
        match self.plat_at_item() {
            Some(item) if self.sel.is_selected(item) => self.plat_take(self.sel.in_order(&self.view).collect(), cx),
            Some(item) => self.plat_take(vec![item], cx),
            None if !self.plat.backpack.is_empty() => self.plat_drop(moving, cx),
            None => self.plat_toast(t("plat.nothing_to_pick_up").to_owned(), cx),
        }
        cx.notify();
    }

    /// Puts the selection into the backpack (the command, also from the context menu).
    pub(super) fn plat_take_selection(&mut self, cx: &mut Context<Self>) {
        let items: Vec<u32> = self.sel.in_order(&self.view).collect();
        match self.plat_at_item() {
            Some(item) if items.is_empty() => self.plat_take(vec![item], cx),
            _ => self.plat_take(items, cx),
        }
    }

    fn plat_take(&mut self, items: Vec<u32>, cx: &mut Context<Self>) {
        let mut taken = 0;
        for item in items {
            let path = self.item_path(item as usize);
            if !self.plat.backpack.contains(&path) {
                self.plat.backpack.push(path);
                taken += 1;
            }
        }
        if !self.items_removable() {
            self.plat.from_read_only = true;
        }
        self.plat.pose = Some((crate::anim::now(), false));
        self.plat_toast(tn!("plat.picked_up", taken, taken), cx);
    }

    /// Empties the backpack into the shown folder: copies its files, or moves them.
    pub(super) fn plat_drop(&mut self, moving: bool, cx: &mut Context<Self>) {
        if self.plat.backpack.is_empty() {
            return;
        }
        if self.is_read_only() || filemar_core::virtual_folder::is_virtual(&self.folder) {
            self.plat_toast(t("plat.cannot_drop_here").to_owned(), cx);
            return cx.notify();
        }
        let paths = std::mem::take(&mut self.plat.backpack);
        let n = paths.len();
        let kind = if moving { OpKind::Move } else { OpKind::Copy };
        let read_only = std::mem::take(&mut self.plat.from_read_only);
        cx.emit(ListEvent::Transfer { kind, paths, read_only, target: self.folder.clone() });
        self.plat_toast(if moving { tn!("plat.dropped_move", n, n) } else { tn!("plat.dropped_copy", n, n) }, cx);
        cx.notify();
    }

    /// Empties the backpack (nothing happens to the files).
    pub(super) fn plat_empty_backpack(&mut self, cx: &mut Context<Self>) {
        self.plat.backpack.clear();
        self.plat.from_read_only = false;
        self.plat_toast(t("plat.backpack_emptied").to_owned(), cx);
        cx.notify();
    }

    /// The context menu at `at`: of item `item` (selected first), or of the folder.
    pub(super) fn plat_context_menu(&mut self, item: Option<u32>, at: V2, cx: &mut Context<Self>) {
        match item {
            Some(item) if self.sel.is_selected(item) => self.sel.cursor = Some(item),
            Some(item) => self.sel.select_only(item),
            None => self.sel.clear(),
        }
        cx.emit(ListEvent::ContextMenu(at.to_point()));
        cx.notify();
    }

    /// Back to the view the tab had before, at the same folder and selection.
    pub(super) fn plat_leave(&mut self, cx: &mut Context<Self>) {
        self.plat.overlay = Overlay::None;
        let mode = self.plat_back_to();
        self.set_mode(mode, cx);
    }
}
