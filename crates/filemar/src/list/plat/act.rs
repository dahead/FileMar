//! What the character does: a step of movement (keys or click-to-move, the parts of a large folder joined at their
//! ends), interacting (E opens the file stood at, an archive is looked into, a stack fans out; ↑ enters the house
//! in front, a house with bars tells why it is locked; both take the ways at the ends), tagging (a jump straight up
//! rings the bell over a file, or the tag key: the item joins or leaves the selection, nothing else happens to it), the context menu and leaving the view. Entering closes a short circle
//! around the character before the next level, skipped with reduced motion.

use super::super::geom::V2;
use super::super::{FileList, ListEvent};
use super::render::Pic;
use super::{Overlay, Then};
use crate::theme::plat as tp;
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
        if let Some((t0, _)) = &self.views.plat.transition {
            if ((now - t0) as f32) >= tp::IRIS
                && let Some((_, then)) = self.views.plat.transition.take()
            {
                self.views.plat.opened = Some(now);
                self.plat_then(then, cx);
            }
            self.views.plat.last = Some(now);
            return true;
        }
        let dt = self.views.plat.last.map_or(1.0 / 60.0, |t| ((now - t) as f32).clamp(0.0, tp::STEP_MAX));
        let (held, pressed) = (self.views.plat.held, self.views.plat.pressed);
        let on = |mask: u32, a: Action| mask & keys_bit(a) != 0;
        let dir = f32::from(u8::from(on(held, Action::Right))) - f32::from(u8::from(on(held, Action::Left)));
        let mut input = Input {
            dir,
            run: self.views.plat.run,
            jump_held: on(held, Action::Jump),
            jump_pressed: on(pressed, Action::Jump),
        };
        self.views.plat.pressed = 0;
        if input.dir != 0.0 || input.jump_pressed {
            self.views.plat.auto = None;
            self.views.plat.moved_once = true;
        } else if let Some(auto) = self.plat_auto_input(now) {
            input = auto;
        }
        let y_before = self.views.plat.body.y;
        let plat = &mut *self.views.plat;
        let ev = plat.body.step(&plat.level, input, dt);
        if let Some(k) = filemar_core::plat::bell::rung(&self.views.plat.level, y_before, &self.views.plat.body) {
            let item = self.views.plat.level.objects[k].item;
            self.plat_toggle(item);
            self.views.plat.rang = Some((item, now));
        }
        if let Some(item) = self.views.plat.pending_use.take() {
            self.plat_use(item, cx);
        }
        let part = self.views.plat.part;
        if ev.edge > 0 && part + 1 < self.plat_parts() {
            self.plat_show_part(part + 1, false, cx);
        } else if ev.edge < 0 && part > 0 {
            self.plat_show_part(part - 1, true, cx);
        }
        self.plat_gather(cx);
        let b = self.views.plat.body;
        let at = if b.grounded { self.views.plat.level.object_at(b.x, b.y) } else { self.views.plat.at };
        let house = self.views.plat.level.house_at(b.x);
        if (at, house) != (self.views.plat.at, self.views.plat.house) {
            (self.views.plat.at, self.views.plat.house) = (at, house);
            if let Some(item) = self.plat_focus_item() {
                self.core.sel.cursor = Some(item);
            }
        }
        let keys = keys_bit(Action::Left) | keys_bit(Action::Right) | keys_bit(Action::Jump);
        let ringing = self.views.plat.rang.is_some_and(|(_, t)| ((now - t) as f32) < tp::RING);
        let moving = !b.resting() || self.views.plat.auto.is_some() || held & keys != 0 || ringing;
        self.views.plat.last = moving.then_some(now);
        moving
    }

    /// What a closed door transition leads to.
    pub(super) fn plat_then(&mut self, then: Then, cx: &mut Context<Self>) {
        match then {
            Then::Enter(path) => self.navigate(path, cx),
            Then::Parent => {
                self.views.plat.came_from = Some(self.core.folder.clone());
                self.go_up(cx);
            }
        }
        cx.notify();
    }

    /// E: takes a way at either end, else opens the file stood at; in front of a house only, says that ↑ enters.
    pub(super) fn plat_interact(&mut self, cx: &mut Context<Self>) {
        if self.views.plat.transition.is_some() {
            return;
        }
        self.views.plat.pose = Some((crate::anim::now(), false));
        if self.plat_take_way(cx) {
            return cx.notify();
        }
        match (self.plat_at_item(), self.plat_house_item()) {
            (Some(item), _) => self.plat_use(item, cx),
            (None, Some(house)) => {
                let name = self.display_name(house as usize).to_owned();
                self.plat_toast(tf!("plat.enter_with", super::hud::key_label(cx, Action::Enter), name), cx);
            }
            (None, None) => self.plat_toast(t("plat.nothing_here").to_owned(), cx),
        }
        cx.notify();
    }

    /// ↑: takes a way at either end, else enters the house in front.
    pub(super) fn plat_enter(&mut self, cx: &mut Context<Self>) {
        if self.views.plat.transition.is_some() {
            return;
        }
        self.views.plat.pose = Some((crate::anim::now(), false));
        if self.plat_take_way(cx) {
            return cx.notify();
        }
        match self.plat_house_item() {
            Some(house) => self.plat_use(house, cx),
            None => self.plat_toast(t("plat.no_house_here").to_owned(), cx),
        }
        cx.notify();
    }

    /// Takes the way up or on when the character stands on the ground at one; returns whether it did.
    fn plat_take_way(&mut self, cx: &mut Context<Self>) -> bool {
        let b = self.views.plat.body;
        if !b.grounded || b.y < GROUND - 0.01 {
            return false;
        }
        let part = self.views.plat.part;
        if (b.x - WAY_UP_X).abs() < WAY_REACH {
            if part > 0 {
                self.plat_show_part(part - 1, true, cx);
            } else {
                self.plat_parent(cx);
            }
            return true;
        }
        if (b.x - self.views.plat.level.way_on_x()).abs() < WAY_REACH {
            if part + 1 < self.plat_parts() {
                self.plat_show_part(part + 1, false, cx);
            } else if let Some(next) = self.plat_next_folder() {
                self.plat_go(Then::Enter(next), cx);
            } else {
                self.plat_toast(t("plat.end_of_level").to_owned(), cx);
            }
            return true;
        }
        false
    }

    /// Enters folder `item`'s house, fans a stack out, or opens the file (an archive is looked into like a folder,
    /// read-only).
    pub(super) fn plat_use(&mut self, item: u32, cx: &mut Context<Self>) {
        if self.plat_is_stack(item) {
            self.plat_fan_out(item, cx);
            let n = self.views.plat.stacks.get(&item).map_or(0, Vec::len);
            return self.plat_toast(tn!("plat.fanned_out", n, n), cx);
        }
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
                let archive =
                    crate::archive::is_archive_name(self.core.listing.name(item as usize)) && !self.is_remote();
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
        if filemar_core::virtual_folder::parent(&self.core.folder, true).is_none() {
            self.plat_toast(t("plat.top_level").to_owned(), cx);
            return cx.notify();
        }
        self.plat_go(Then::Parent, cx);
    }

    /// Toggles the highlighted item in the selection.
    pub(super) fn plat_tag(&mut self, cx: &mut Context<Self>) {
        match self.plat_focus_item() {
            Some(item) => {
                self.plat_toggle(item);
                self.views.plat.pose = Some((crate::anim::now(), true));
            }
            None => self.plat_toast(t("plat.nothing_to_tag").to_owned(), cx),
        }
        cx.notify();
    }

    /// The context menu at `at`: of item `item` (selected first), or of the folder.
    pub(super) fn plat_context_menu(&mut self, item: Option<u32>, at: V2, cx: &mut Context<Self>) {
        match item {
            Some(item) if self.core.sel.is_selected(item) => self.core.sel.cursor = Some(item),
            Some(item) => {
                self.core.sel.clear();
                self.plat_toggle(item);
            }
            None => self.core.sel.clear(),
        }
        cx.emit(ListEvent::ContextMenu(at.to_point()));
        cx.notify();
    }

    /// Back to the view the tab had before, at the same folder and selection.
    pub(super) fn plat_leave(&mut self, cx: &mut Context<Self>) {
        self.views.plat.overlay = Overlay::None;
        let mode = self.plat_back_to();
        self.set_mode(mode, cx);
    }
}
