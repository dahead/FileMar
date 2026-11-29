//! What the character does: a step of movement (keys or click-to-move, the parts of a large folder joined at their
//! ends), interacting (E opens the file stood at, an archive is looked into, a stack fans out; ↑ enters the house
//! in front, a house with bars tells why it is locked; both take the ways at the ends), tagging (a jump straight up
//! rings the bell over a file, or the tag key: the item joins or leaves the selection, nothing else happens to it), the context menu and leaving the view. Entering closes a short circle
//! around the character before the next level, skipped with reduced motion.

use super::super::geom::V2;
use super::super::{FileList, ListEvent};
use super::Plat;
use super::render::Pic;
use super::{Overlay, Then};
use crate::list::view_cx::{ListRequest, ViewMut};
use crate::theme::plat as tp;
use filemar_fs::listing::ItemIx;
use filemar_i18n::t;
use filemar_i18n::{tf, tn};
use filemar_scenes::plat::Action;
use filemar_scenes::plat::Input;
use filemar_scenes::plat::{GROUND, WAY_REACH, WAY_UP_X};
use gpui::Context;

/// The bit of an action in the held and pressed masks.
pub(super) fn keys_bit(a: Action) -> u32 {
    1 << (Action::ALL.iter().position(|&x| x == a).unwrap_or(31) as u32)
}

impl Plat {
    /// Moves the character for the time since the last frame; returns whether the next frame moves on.
    pub(super) fn step(&mut self, vcx: &mut ViewMut<'_>, now: f64, cx: &mut Context<FileList>) -> bool {
        if let Some((t0, _)) = &self.camera.transition {
            if ((now - t0) as f32) >= tp::IRIS
                && let Some((_, then)) = self.camera.transition.take()
            {
                self.camera.opened = Some(now);
                self.then(vcx, then, cx);
            }
            self.player.last = Some(now);
            return true;
        }
        let dt = self.player.last.map_or(1.0 / 60.0, |t| ((now - t) as f32).clamp(0.0, tp::STEP_MAX));
        let (held, pressed) = (self.player.held, self.player.pressed);
        let on = |mask: u32, a: Action| mask & keys_bit(a) != 0;
        let dir = f32::from(u8::from(on(held, Action::Right))) - f32::from(u8::from(on(held, Action::Left)));
        let mut input = Input {
            dir,
            run: self.player.run,
            jump_held: on(held, Action::Jump),
            jump_pressed: on(pressed, Action::Jump),
        };
        self.player.pressed = 0;
        if input.dir != 0.0 || input.jump_pressed {
            self.player.auto = None;
            self.screen.moved_once = true;
        } else if let Some(auto) = self.auto_input(vcx, now) {
            input = auto;
        }
        let y_before = self.player.body.y();
        let ev = self.player.body.step(&self.course.level, input, dt);
        if let Some(k) = filemar_scenes::plat::bell_rung(&self.course.level, y_before, &self.player.body) {
            let item = self.course.level.objects[k].item;
            self.toggle(vcx, item);
            self.screen.rang = Some((vcx.core.content().item_ref(item), now));
        }
        if let Some(item) = self.player.pending_use.take() {
            self.use_aimed(vcx, item, cx);
        }
        let part = self.course.part;
        if ev.edge > 0 && part + 1 < self.parts(&vcx.read()) {
            self.show_part(vcx, part + 1, false, cx);
        } else if ev.edge < 0 && part > 0 {
            self.show_part(vcx, part - 1, true, cx);
        }
        self.gather(vcx, cx);
        let b = self.player.body;
        let at = if b.grounded() { self.course.level.object_at(b.x(), b.y()) } else { self.course.at };
        let house = self.course.level.house_at(b.x());
        if (at, house) != (self.course.at, self.course.house) {
            (self.course.at, self.course.house) = (at, house);
            if let Some(item) = self.focus_item(&vcx.read()) {
                vcx.core.sel_mut().set_cursor(Some(item));
            }
        }
        let keys = keys_bit(Action::Left) | keys_bit(Action::Right) | keys_bit(Action::Jump);
        let ringing = self.screen.rang.is_some_and(|(_, t)| ((now - t) as f32) < tp::RING);
        let moving = !b.resting() || self.player.auto.is_some() || held & keys != 0 || ringing;
        self.player.last = moving.then_some(now);
        moving
    }

    /// What a closed door transition leads to.
    pub(super) fn then(&mut self, vcx: &mut ViewMut<'_>, then: Then, cx: &mut Context<FileList>) {
        match then {
            Then::Enter(path) => vcx.request(ListRequest::Navigate { path, reselect: None }),
            Then::Parent => {
                self.course.came_from = Some(vcx.core.folder().to_path_buf());
                vcx.request(ListRequest::GoUp);
            }
        }
        cx.notify();
    }

    /// E: takes a way at either end, else opens the file stood at; in front of a house only, says that ↑ enters.
    pub(super) fn interact(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        if self.camera.transition.is_some() {
            return;
        }
        self.player.pose = Some((crate::anim::now(), false));
        if self.take_way(vcx, cx) {
            return cx.notify();
        }
        match (self.at_item(&vcx.read()), self.house_item(&vcx.read())) {
            (Some(item), _) => self.use_aimed(vcx, item, cx),
            (None, Some(house)) => {
                let name = vcx.display_name(house).to_owned();
                self.toast(tf!("plat.enter_with", super::hud::key_label(cx, Action::Enter), name), cx);
            }
            (None, None) => self.toast(t("plat.nothing_here").to_owned(), cx),
        }
        cx.notify();
    }

    /// ↑: takes a way at either end, else enters the house in front.
    pub(super) fn enter(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        if self.camera.transition.is_some() {
            return;
        }
        self.player.pose = Some((crate::anim::now(), false));
        if self.take_way(vcx, cx) {
            return cx.notify();
        }
        match self.house_item(&vcx.read()) {
            Some(house) => self.use_aimed(vcx, house, cx),
            None => self.toast(t("plat.no_house_here").to_owned(), cx),
        }
        cx.notify();
    }

    /// Takes the way up or on when the character stands on the ground at one; returns whether it did.
    fn take_way(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) -> bool {
        let b = self.player.body;
        if !b.grounded() || b.y() < GROUND - 0.01 {
            return false;
        }
        let part = self.course.part;
        if (b.x() - WAY_UP_X).abs() < WAY_REACH {
            if part > 0 {
                self.show_part(vcx, part - 1, true, cx);
            } else {
                self.parent(vcx, cx);
            }
            return true;
        }
        if (b.x() - self.course.level.way_on_x()).abs() < WAY_REACH {
            if part + 1 < self.parts(&vcx.read()) {
                self.show_part(vcx, part + 1, false, cx);
            } else if let Some(next) = self.next_folder() {
                self.go(vcx, Then::Enter(next), cx);
            } else {
                self.toast(t("plat.end_of_level").to_owned(), cx);
            }
            return true;
        }
        false
    }

    /// Enters folder `item`'s house, fans a stack out, or opens the file (an archive is looked into like a folder,
    /// read-only).
    pub(super) fn use_aimed(&mut self, vcx: &mut ViewMut<'_>, item: ItemIx, cx: &mut Context<FileList>) {
        if self.is_stack(&vcx.read(), item) {
            self.fan_out(vcx, item, cx);
            let n = self.stacks_now(&vcx.read()).and_then(|s| s.stacks.get(&item)).map_or(0, Vec::len);
            return self.toast(tn!("plat.fanned_out", n, n), cx);
        }
        let path = vcx.item_path(item);
        let name = vcx.display_name(item).to_owned();
        match self.pic(&vcx.read(), item) {
            Pic::Gate => self.toast(tf!("plat.locked_gate", name), cx),
            Pic::Loop => {
                self.toast(tf!("plat.loop_portal", name), cx);
                self.go(vcx, Then::Enter(path), cx);
            }
            Pic::Door | Pic::Portal => self.go(vcx, Then::Enter(path), cx),
            Pic::File(_) | Pic::Critter(_) => {
                let archive = crate::archive::is_archive_name(vcx.core.listing().name(item))
                    && !vcx.core.place().kind().is_remote();
                if archive {
                    return self.go(vcx, Then::Enter(path), cx);
                }
                if vcx.core.place().kind().items_local() {
                    cx.emit(ListEvent::Opened(vec![path.clone()]));
                }
                vcx.core.open_files(vec![path]);
                self.toast(tf!("plat.opening", name), cx);
            }
        }
    }

    /// Up to the parent folder.
    pub(super) fn parent(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        if vcx.core.place().parent(true).is_none() {
            self.toast(t("plat.top_level").to_owned(), cx);
            return cx.notify();
        }
        self.go(vcx, Then::Parent, cx);
    }

    /// Toggles the highlighted item in the selection.
    pub(super) fn tag(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        match self.focus_item(&vcx.read()) {
            Some(item) => {
                self.toggle(vcx, item);
                self.player.pose = Some((crate::anim::now(), true));
            }
            None => self.toast(t("plat.nothing_to_tag").to_owned(), cx),
        }
        cx.notify();
    }

    /// The context menu at `at`: of item `item` (selected first), or of the folder.
    pub(super) fn context_menu(
        &mut self,
        vcx: &mut ViewMut<'_>,
        item: Option<ItemIx>,
        at: V2,
        cx: &mut Context<FileList>,
    ) {
        match item {
            Some(item) if vcx.core.sel().is_selected(item) => vcx.core.sel_mut().set_cursor(Some(item)),
            Some(item) => {
                vcx.core.sel_mut().clear();
                self.toggle(vcx, item);
            }
            None => vcx.core.sel_mut().clear(),
        }
        cx.emit(ListEvent::ContextMenu(at.to_point()));
        cx.notify();
    }

    /// Back to the view the tab had before, at the same folder and selection.
    pub(super) fn leave(&mut self, vcx: &mut ViewMut<'_>) {
        self.screen.overlay = Overlay::None;
        let mode = self.back_to();
        vcx.request(ListRequest::SetMode(mode));
    }
}
