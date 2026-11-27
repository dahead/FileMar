//! What the player does: use (walk through the aimed door, open the aimed file), the selector (toggle the aimed item
//! in the selection; Shift: every file around it), pick up into the inventory and drop it in another room (copy;
//! with Shift: move – both undoable jobs), walk out to the parent folder, the context menu at the crosshair and
//! leaving the view. Walking through a door or out of the room is a short glide, skipped with reduced motion.

use super::super::{FileList, ListEvent};
use super::{Overlay, Target, Then};
use crate::shared::Shared;
use crate::theme::fps as tf;
use filemar_core::file_ops::OpKind;
use filemar_core::fps::room::Opening;
use filemar_core::fps::walk::{Glide, Player};
use filemar_core::i18n::t;
use filemar_core::{tf, tn};
use gpui::{Context, Window};

impl FileList {
    /// Glides the player to `(x, y)` looking along `angle`, then does `then`.
    fn fps_walk_to(&mut self, (x, y, angle): (f32, f32, f32), duration: f32, then: Then, cx: &mut Context<Self>) {
        let d = crate::anim::duration(duration, &Shared::get(cx).settings);
        let p = self.views.fps.player;
        let glide = Glide { from: (p.x, p.y, p.angle), to: (x, y, angle), start: crate::anim::now(), duration: d };
        self.views.fps.glide = Some((glide, then));
        self.views.fps.held = 0;
        cx.notify();
    }

    /// What a glide ends with.
    pub(super) fn fps_then(&mut self, then: Then, cx: &mut Context<Self>) {
        match then {
            Then::Enter(path) => self.navigate(path, cx),
            Then::Parent => {
                self.views.fps.came_from = Some(self.core.folder.clone());
                self.go_up(cx);
            }
            Then::Teleport(item) => self.fps_teleport_to(item),
            Then::Wing(w) => {
                // The plan may have changed during the glide or beam: follow the list first, then check the wing.
                self.fps_sync();
                if w as usize >= self.views.fps.plan.wings.len() {
                    return cx.notify();
                }
                let from = self.views.fps.wing;
                self.views.fps.wing = w;
                self.fps_build_room(None);
                self.views.fps.built =
                    Some((self.core.load_generation, self.core.view_version, self.core.content_version, w));
                let r = &self.views.fps.room;
                self.views.fps.player = match r.door_of(Opening::Wing(from)).map(|d| r.doors[d]) {
                    Some(d) => {
                        let (x, y) = d.front(0.7);
                        Player::at(r, x, y, d.facing() + std::f32::consts::PI)
                    }
                    None => Player::at(r, r.spawn.0, r.spawn.1, r.spawn.2),
                };
            }
        }
        cx.notify();
    }

    /// Walks through the aimed door or opens the aimed file (an archive opens like a folder).
    pub(super) fn fps_use(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.views.fps.aim else { return };
        match target {
            Target::Door(d) => {
                let door = self.views.fps.room.doors[d as usize];
                if door.opening == Opening::Exit {
                    return self.fps_parent(cx);
                }
                let Some(then) = self.fps_door_then(d as usize) else { return };
                let (x, y) = door.front(0.05);
                self.fps_walk_to((x, y, door.facing()), tf::ENTER, then, cx);
            }
            Target::File(item) => {
                let path = self.item_path(item as usize);
                let archive =
                    crate::archive::is_archive_name(self.core.listing.name(item as usize)) && !self.is_remote();
                if archive {
                    return self.navigate(path, cx);
                }
                if self.has_local_items() {
                    cx.emit(ListEvent::Opened(vec![path.clone()]));
                }
                self.open_files(vec![path]);
                self.fps_toast(tf!("fps.opening", self.display_name(item as usize)), cx);
            }
        }
    }

    /// Walks out through the exit to the parent folder.
    pub(super) fn fps_parent(&mut self, cx: &mut Context<Self>) {
        if filemar_core::virtual_folder::parent(&self.core.folder, true).is_none() {
            self.fps_toast(t("fps.top_level").to_owned(), cx);
            return cx.notify();
        }
        let exit = self.views.fps.room.way_out().filter(|_| self.views.fps.wing == 0).copied();
        match exit {
            Some(d) => {
                let (x, y) = d.front(0.05);
                self.fps_walk_to((x, y, d.facing()), tf::LEAVE, Then::Parent, cx);
            }
            None => self.fps_then(Then::Parent, cx),
        }
    }

    /// The selector: toggles the aimed item in the selection; `area` toggles every file around it at once.
    pub(super) fn fps_fire(&mut self, area: bool, cx: &mut Context<Self>) {
        self.views.fps.fired = Some(crate::anim::now());
        let target = self.views.fps.aim;
        let item = target.and_then(|t| self.fps_target_item(t));
        if area {
            let center = match target {
                Some(Target::File(i)) => self
                    .views
                    .fps
                    .room
                    .spot_of(i)
                    .map(|s| (self.views.fps.room.spots[s].x, self.views.fps.room.spots[s].y)),
                Some(Target::Door(d)) => Some(self.views.fps.room.doors[d as usize].front(0.5)),
                None => None,
            };
            if let Some((cx0, cy0)) = center {
                let r2 = tf::AREA_RADIUS * tf::AREA_RADIUS;
                let near: Vec<u32> = self
                    .views
                    .fps
                    .room
                    .spots
                    .iter()
                    .filter(|s| (s.x - cx0).powi(2) + (s.y - cy0).powi(2) <= r2)
                    .map(|s| s.item)
                    .collect();
                let on = !near.iter().all(|&i| self.core.sel.is_selected(i));
                for &i in &near {
                    self.core.sel.set(i, on);
                }
                self.fps_toast(
                    if on {
                        tn!("fps.area_tagged", near.len(), near.len())
                    } else {
                        tn!("fps.area_untagged", near.len(), near.len())
                    },
                    cx,
                );
            }
        } else if let Some(item) = item {
            self.core.sel.toggle(item);
        }
        if let Some(item) = item {
            self.core.sel.cursor = Some(item);
        }
        cx.notify();
    }

    /// Picks the aimed item up (all tagged items when it is tagged); aiming at nothing drops the inventory here.
    pub(super) fn fps_pick_up(&mut self, moving: bool, cx: &mut Context<Self>) {
        match self.views.fps.aim.and_then(|t| self.fps_target_item(t)) {
            Some(item) if self.core.sel.is_selected(item) => {
                self.fps_take(self.core.sel.in_order(&self.core.view).collect(), cx)
            }
            Some(item) => self.fps_take(vec![item], cx),
            None if !self.views.fps.inventory.is_empty() => self.fps_drop(moving, cx),
            None => self.fps_toast(t("fps.nothing_to_pick_up").to_owned(), cx),
        }
        cx.notify();
    }

    /// Picks up the selection (the command, also from the context menu).
    pub(super) fn fps_take_selection(&mut self, cx: &mut Context<Self>) {
        let items: Vec<u32> = self.core.sel.in_order(&self.core.view).collect();
        match self.views.fps.aim.and_then(|t| self.fps_target_item(t)) {
            Some(item) if items.is_empty() => self.fps_take(vec![item], cx),
            _ => self.fps_take(items, cx),
        }
    }

    fn fps_take(&mut self, items: Vec<u32>, cx: &mut Context<Self>) {
        let mut taken = 0;
        for item in items {
            let path = self.item_path(item as usize);
            if !self.views.fps.inventory.contains(&path) {
                self.views.fps.inventory.push(path);
                taken += 1;
            }
        }
        if !self.items_removable() {
            self.views.fps.from_read_only = true;
        }
        self.fps_toast(tn!("fps.picked_up", taken, taken), cx);
    }

    /// Drops the inventory into the shown folder: copies it, or moves it.
    pub(super) fn fps_drop(&mut self, moving: bool, cx: &mut Context<Self>) {
        if self.views.fps.inventory.is_empty() {
            return;
        }
        if self.is_read_only() || filemar_core::virtual_folder::is_virtual(&self.core.folder) {
            self.fps_toast(t("fps.cannot_drop_here").to_owned(), cx);
            return cx.notify();
        }
        let paths = std::mem::take(&mut self.views.fps.inventory);
        let n = paths.len();
        let kind = if moving { OpKind::Move } else { OpKind::Copy };
        let read_only = std::mem::take(&mut self.views.fps.from_read_only);
        cx.emit(ListEvent::Transfer { kind, paths, read_only, target: self.core.folder.clone() });
        self.fps_toast(if moving { tn!("fps.dropped_move", n, n) } else { tn!("fps.dropped_copy", n, n) }, cx);
        cx.notify();
    }

    /// Empties the inventory (nothing happens to the files).
    pub(super) fn fps_empty_inventory(&mut self, cx: &mut Context<Self>) {
        self.views.fps.inventory.clear();
        self.views.fps.from_read_only = false;
        self.fps_toast(t("fps.inventory_emptied").to_owned(), cx);
        cx.notify();
    }

    /// The context menu at the crosshair: of the aimed item (selected first), or of the folder.
    pub(super) fn fps_context_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.fps_unlock(window);
        match self.views.fps.aim.and_then(|t| self.fps_target_item(t)) {
            Some(item) if self.core.sel.is_selected(item) => self.core.sel.cursor = Some(item),
            Some(item) => self.core.sel.select_only(item),
            None => self.core.sel.clear(),
        }
        cx.emit(ListEvent::ContextMenu(self.views.fps.area.center().to_point()));
        cx.notify();
    }

    /// Back to the view the tab had before, at the same folder and selection.
    pub(super) fn fps_leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.fps_unlock(window);
        self.views.fps.overlay = Overlay::None;
        let mode = self.fps_back_to();
        self.set_mode(mode, cx);
    }
}
