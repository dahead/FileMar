//! What the player does: use (walk through the aimed door, open the aimed file), the selector (toggle the aimed item
//! in the selection; Shift: every file around it), walk out to the parent folder, the context menu at the crosshair
//! and leaving the view. Walking through a door or out of the room is a short glide, skipped with reduced motion.
//! Picking up and dropping is the [`crate::pack`]'s.

use super::hud::FpsHud;
use super::level::Level;
use super::{Fps, Overlay, Target, Then};
use crate::model::{Opening, Task};
use crate::theme as tf;
use filemar_core::settings::ClassicMode;
use filemar_fs::listing::ItemIx;
use filemar_fs::path::Place;
use filemar_i18n::t;
use filemar_i18n::{tf, tn};
use filemar_view::view_cx::ViewEvent;
use filemar_view::view_cx::{ListRequest, ViewMut};
use gpui::App;
use gpui::Window;

impl Fps {
    /// What a glide ends with.
    pub(crate) fn then(&mut self, vcx: &mut ViewMut<'_>, then: Then) {
        match then {
            Then::Enter(place) => vcx.request(ListRequest::Navigate { place, reselect: None }),
            Then::Parent => {
                self.level.came_from = vcx.core.place().cloned();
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
                    return vcx.notify();
                }
                let place = self.level.enter_wing(vcx, w);
                self.steer.place(&self.level.room, place);
            }
        }
        vcx.notify();
    }

    /// Walks through the aimed door or opens the aimed file (an archive opens like a folder).
    pub(crate) fn use_aimed(&mut self, vcx: &mut ViewMut<'_>, cx: &mut App) {
        let Some(target) = self.level.aimed(&vcx.read(), self.arms.aim) else { return };
        match target {
            Target::Door(d) => {
                let door = self.level.room.doors()[d as usize];
                if door.opening == Opening::Exit {
                    return self.parent(vcx, cx);
                }
                let Some(then) = self.level.door_then(&vcx.read(), d as usize) else { return };
                let (x, y) = door.front(0.05);
                self.steer.walk_to(vcx, (x, y, door.facing()), tf::ENTER, then, cx);
            }
            Target::File(item) => {
                // An archive opens like a folder (a file on a server is no place).
                if let Some(place @ Place::Archive(_)) = vcx.item_place(item) {
                    return vcx.request(ListRequest::Navigate { place, reselect: None });
                }
                let Some(file) = vcx.item_location(item) else { return };
                if vcx.core.place_is(Place::items_local)
                    && let Some(path) = file.item_path()
                {
                    vcx.emit(ViewEvent::Opened(vec![path]));
                }
                vcx.request(ListRequest::OpenFiles(vec![file]));
                self.screen.toast(vcx, tf!("fps.opening", vcx.display_name(item)));
            }
        }
    }

    /// Walks out through the exit to the parent folder.
    pub(crate) fn parent(&mut self, vcx: &mut ViewMut<'_>, cx: &mut App) {
        if vcx.core.parent(true).is_none() {
            self.screen.toast(vcx, t("fps.top_level").to_owned());
            return vcx.notify();
        }
        let exit = self.level.room.way_out().filter(|_| self.level.wing == 0).copied();
        match exit {
            Some(d) => {
                let (x, y) = d.front(0.05);
                self.steer.walk_to(vcx, (x, y, d.facing()), tf::LEAVE, Then::Parent, cx);
            }
            None => self.then(vcx, Then::Parent),
        }
    }

    /// Back to the view the tab had before, at the same folder and selection.
    pub(crate) fn leave_view(&mut self, vcx: &mut ViewMut<'_>, window: &mut Window) {
        self.steer.look.unlock(window);
        self.screen.overlay = Overlay::None;
        let mode = self.back_to.filter(|&m| m != crate::MODE).unwrap_or(ClassicMode::Details.id());
        vcx.request(ListRequest::SetMode(mode));
    }
}

/// The selector's `task` at `target`: toggles its item in the selection, or (second) every file around it at once.
pub(crate) fn select(vcx: &mut ViewMut<'_>, level: &Level, target: Option<Target>, task: Task, hud: &mut FpsHud) {
    let item = target.and_then(|t| level.target_item(t));
    if task == Task::Second {
        let room = &level.room;
        let center = match target {
            Some(Target::File(i)) => room.spot_of(i).map(|s| (room.spots()[s].x, room.spots()[s].y)),
            Some(Target::Door(d)) => Some(room.doors()[d as usize].front(0.5)),
            None => None,
        };
        if let Some((cx0, cy0)) = center {
            let r2 = tf::AREA_RADIUS * tf::AREA_RADIUS;
            let near: Vec<ItemIx> = room
                .spots()
                .iter()
                .filter(|s| (s.x - cx0).powi(2) + (s.y - cy0).powi(2) <= r2)
                .map(|s| s.item)
                .collect();
            let on = !near.iter().all(|&i| vcx.core.sel().is_selected(i));
            for &i in &near {
                vcx.core.sel_mut().set(i, on);
            }
            hud.toast(
                vcx,
                if on {
                    tn!("fps.area_tagged", near.len(), near.len())
                } else {
                    tn!("fps.area_untagged", near.len(), near.len())
                },
            );
        }
    } else if let Some(item) = item {
        vcx.core.sel_mut().toggle(item);
    }
    if let Some(item) = item {
        vcx.core.sel_mut().set_cursor(Some(item));
    }
    vcx.notify();
}

/// The context menu at the crosshair (`at`): of the aimed item (selected first), or of the folder.
pub(crate) fn context_menu(vcx: &mut ViewMut<'_>, aimed: Option<ItemIx>, at: gpui::Point<gpui::Pixels>) {
    match aimed {
        Some(item) if vcx.core.sel().is_selected(item) => vcx.core.sel_mut().set_cursor(Some(item)),
        Some(item) => vcx.core.sel_mut().select_only(item),
        None => vcx.core.sel_mut().clear(),
    }
    vcx.emit(ViewEvent::ContextMenu(at));
    vcx.notify();
}
