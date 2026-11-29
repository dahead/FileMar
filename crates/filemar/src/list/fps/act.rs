//! What the player does: use (walk through the aimed door, open the aimed file), the selector (toggle the aimed item
//! in the selection; Shift: every file around it), pick up into the inventory and drop it in another room (copy;
//! with Shift: move – both undoable jobs), walk out to the parent folder, the context menu at the crosshair and
//! leaving the view. Walking through a door or out of the room is a short glide, skipped with reduced motion.

use super::super::{FileList, ListEvent};
use super::Fps;
use super::{Overlay, Target, Then};
use crate::list::view_cx::{ListRequest, ViewMut};
use crate::shared::Shared;
use crate::theme::fps as tf;
use filemar_fs::listing::ItemIx;
use filemar_fs::transfer::OpKind;
use filemar_i18n::t;
use filemar_i18n::{tf, tn};
use filemar_scenes::fps::Opening;
use filemar_scenes::fps::{Glide, Player};
use gpui::{Context, Window};

impl Fps {
    /// Glides the player to `(x, y)` looking along `angle`, then does `then`.
    fn walk_to(&mut self, (x, y, angle): (f32, f32, f32), duration: f32, then: Then, cx: &mut Context<FileList>) {
        let d = crate::anim::duration(duration, Shared::get(cx).settings());
        let p = self.steer.player;
        let glide =
            Glide { from: (p.x(), p.y(), p.angle()), to: (x, y, angle), start: crate::anim::now(), duration: d };
        self.steer.glide = Some((glide, then));
        self.steer.held = 0;
        cx.notify();
    }

    /// What a glide ends with.
    pub(super) fn then(&mut self, vcx: &mut ViewMut<'_>, then: Then, cx: &mut Context<FileList>) {
        match then {
            Then::Enter(path) => vcx.request(ListRequest::Navigate { path, reselect: None }),
            Then::Parent => {
                self.level.came_from = Some(vcx.core.folder().to_path_buf());
                vcx.request(ListRequest::GoUp);
            }
            Then::Teleport(r) => {
                if let Some(item) = vcx.core.content().resolve(r) {
                    self.teleport_to(vcx, item);
                }
            }
            Then::Wing(w) => {
                // The plan may have changed during the glide or beam: follow the list first, then check the wing.
                self.sync(vcx);
                if w as usize >= self.level.plan.wings.len() {
                    return cx.notify();
                }
                let from = self.level.wing;
                self.level.wing = w;
                self.build_room(vcx, None);
                self.level.built = Some((vcx.core.view_stamp(), vcx.core.content().version(), w));
                let r = &self.level.room;
                self.steer.player = match r.door_of(Opening::Wing(from)).map(|d| r.doors()[d]) {
                    Some(d) => {
                        let (x, y) = d.front(0.7);
                        Player::at(r, x, y, d.facing() + std::f32::consts::PI)
                    }
                    None => Player::at(r, r.spawn().0, r.spawn().1, r.spawn().2),
                };
            }
        }
        cx.notify();
    }

    /// Walks through the aimed door or opens the aimed file (an archive opens like a folder).
    pub(super) fn use_aimed(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        let Some(target) = self.aimed(&vcx.read()) else { return };
        match target {
            Target::Door(d) => {
                let door = self.level.room.doors()[d as usize];
                if door.opening == Opening::Exit {
                    return self.parent(vcx, cx);
                }
                let Some(then) = self.door_then(&vcx.read(), d as usize) else { return };
                let (x, y) = door.front(0.05);
                self.walk_to((x, y, door.facing()), tf::ENTER, then, cx);
            }
            Target::File(item) => {
                let path = vcx.item_path(item);
                let archive = crate::archive::is_archive_name(vcx.core.listing().name(item))
                    && !vcx.core.place().kind().is_remote();
                if archive {
                    return vcx.request(ListRequest::Navigate { path, reselect: None });
                }
                if vcx.core.place().kind().items_local() {
                    cx.emit(ListEvent::Opened(vec![path.clone()]));
                }
                vcx.core.open_files(vec![path]);
                self.toast(tf!("fps.opening", vcx.display_name(item)), cx);
            }
        }
    }

    /// Walks out through the exit to the parent folder.
    pub(super) fn parent(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        if vcx.core.place().parent(true).is_none() {
            self.toast(t("fps.top_level").to_owned(), cx);
            return cx.notify();
        }
        let exit = self.level.room.way_out().filter(|_| self.level.wing == 0).copied();
        match exit {
            Some(d) => {
                let (x, y) = d.front(0.05);
                self.walk_to((x, y, d.facing()), tf::LEAVE, Then::Parent, cx);
            }
            None => self.then(vcx, Then::Parent, cx),
        }
    }

    /// The selector: toggles the aimed item in the selection; `area` toggles every file around it at once.
    pub(super) fn fire(&mut self, vcx: &mut ViewMut<'_>, area: bool, cx: &mut Context<FileList>) {
        self.arms.fired = Some(crate::anim::now());
        let target = self.aimed(&vcx.read());
        let item = target.and_then(|t| self.target_item(t));
        if area {
            let center = match target {
                Some(Target::File(i)) => {
                    self.level.room.spot_of(i).map(|s| (self.level.room.spots()[s].x, self.level.room.spots()[s].y))
                }
                Some(Target::Door(d)) => Some(self.level.room.doors()[d as usize].front(0.5)),
                None => None,
            };
            if let Some((cx0, cy0)) = center {
                let r2 = tf::AREA_RADIUS * tf::AREA_RADIUS;
                let near: Vec<ItemIx> = self
                    .level
                    .room
                    .spots()
                    .iter()
                    .filter(|s| (s.x - cx0).powi(2) + (s.y - cy0).powi(2) <= r2)
                    .map(|s| s.item)
                    .collect();
                let on = !near.iter().all(|&i| vcx.core.sel().is_selected(i));
                for &i in &near {
                    vcx.core.sel_mut().set(i, on);
                }
                self.toast(
                    if on {
                        tn!("fps.area_tagged", near.len(), near.len())
                    } else {
                        tn!("fps.area_untagged", near.len(), near.len())
                    },
                    cx,
                );
            }
        } else if let Some(item) = item {
            vcx.core.sel_mut().toggle(item);
        }
        if let Some(item) = item {
            vcx.core.sel_mut().set_cursor(Some(item));
        }
        cx.notify();
    }

    /// Picks the aimed item up (all tagged items when it is tagged); aiming at nothing drops the inventory here.
    pub(super) fn pick_up(&mut self, vcx: &mut ViewMut<'_>, moving: bool, cx: &mut Context<FileList>) {
        match self.aimed_item(&vcx.read()) {
            Some(item) if vcx.core.sel().is_selected(item) => {
                self.take(vcx, vcx.core.sel().in_order(vcx.core.shown().view()).collect(), cx)
            }
            Some(item) => self.take(vcx, vec![item], cx),
            None if !self.pack.inventory.is_empty() => self.drop(vcx, moving, cx),
            None => self.toast(t("fps.nothing_to_pick_up").to_owned(), cx),
        }
        cx.notify();
    }

    /// Picks up the selection (the command, also from the context menu).
    pub(super) fn take_selection(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        let items: Vec<ItemIx> = vcx.core.sel().in_order(vcx.core.shown().view()).collect();
        match self.aimed_item(&vcx.read()) {
            Some(item) if items.is_empty() => self.take(vcx, vec![item], cx),
            _ => self.take(vcx, items, cx),
        }
    }

    fn take(&mut self, vcx: &mut ViewMut<'_>, items: Vec<ItemIx>, cx: &mut Context<FileList>) {
        let mut taken = 0;
        for item in items {
            let path = vcx.item_path(item);
            if !self.pack.inventory.contains(&path) {
                self.pack.inventory.push(path);
                taken += 1;
            }
        }
        if !vcx.core.place().kind().items_removable() {
            self.pack.from_read_only = true;
        }
        self.toast(tn!("fps.picked_up", taken, taken), cx);
    }

    /// Drops the inventory into the shown folder: copies it, or moves it.
    pub(super) fn drop(&mut self, vcx: &mut ViewMut<'_>, moving: bool, cx: &mut Context<FileList>) {
        if self.pack.inventory.is_empty() {
            return;
        }
        if !vcx.core.place().kind().takes_items() {
            self.toast(t("fps.cannot_drop_here").to_owned(), cx);
            return cx.notify();
        }
        let paths = std::mem::take(&mut self.pack.inventory);
        let n = paths.len();
        let kind = if moving { OpKind::Move } else { OpKind::Copy };
        let read_only = std::mem::take(&mut self.pack.from_read_only);
        cx.emit(ListEvent::Transfer { kind, paths, read_only, target: vcx.core.folder().to_path_buf() });
        self.toast(if moving { tn!("fps.dropped_move", n, n) } else { tn!("fps.dropped_copy", n, n) }, cx);
        cx.notify();
    }

    /// Empties the inventory (nothing happens to the files).
    pub(super) fn empty_inventory(&mut self, cx: &mut Context<FileList>) {
        self.pack.inventory.clear();
        self.pack.from_read_only = false;
        self.toast(t("fps.inventory_emptied").to_owned(), cx);
        cx.notify();
    }

    /// The context menu at the crosshair: of the aimed item (selected first), or of the folder.
    pub(super) fn context_menu(&mut self, vcx: &mut ViewMut<'_>, window: &mut Window, cx: &mut Context<FileList>) {
        self.unlock(window);
        match self.aimed_item(&vcx.read()) {
            Some(item) if vcx.core.sel().is_selected(item) => vcx.core.sel_mut().set_cursor(Some(item)),
            Some(item) => vcx.core.sel_mut().select_only(item),
            None => vcx.core.sel_mut().clear(),
        }
        cx.emit(ListEvent::ContextMenu(self.paint.area.center().to_point()));
        cx.notify();
    }

    /// Back to the view the tab had before, at the same folder and selection.
    pub(super) fn leave(&mut self, vcx: &mut ViewMut<'_>, window: &mut Window) {
        self.unlock(window);
        self.screen.overlay = Overlay::None;
        let mode = self.back_to();
        vcx.request(ListRequest::SetMode(mode));
    }
}
