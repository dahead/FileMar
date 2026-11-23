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
        };
        self.plat.pressed = 0;
        if input.dir != 0.0 || input.jump_pressed {
            self.plat.auto = None;
            self.plat.moved_once = true;
        } else if let Some(auto) = self.plat_auto_input(now) {
            input = auto;
        }
        let y_before = self.plat.body.y;
        let ev = self.plat.body.step(&self.plat.level, input, dt);
        if let Some(k) = filemar_core::plat::bell::rung(&self.plat.level, y_before, &self.plat.body) {
            let item = self.plat.level.objects[k].item;
            self.plat_toggle(item);
            self.plat.rang = Some((item, now));
        }
        if let Some(item) = self.plat.pending_use.take() {
            self.plat_use(item, cx);
        }
        let part = self.plat.part;
        if ev.edge > 0 && part + 1 < self.plat_parts() {
            self.plat_show_part(part + 1, false, cx);
        } else if ev.edge < 0 && part > 0 {
            self.plat_show_part(part - 1, true, cx);
        }
        self.plat_gather(cx);
        let b = self.plat.body;
        let at = if b.grounded { self.plat.level.object_at(b.x, b.y) } else { self.plat.at };
        let house = self.plat.level.house_at(b.x);
        if (at, house) != (self.plat.at, self.plat.house) {
            (self.plat.at, self.plat.house) = (at, house);
            if let Some(item) = self.plat_focus_item() {
                self.sel.cursor = Some(item);
            }
        }
        let keys = keys_bit(Action::Left) | keys_bit(Action::Right) | keys_bit(Action::Jump);
        let ringing = self.plat.rang.is_some_and(|(_, t)| ((now - t) as f32) < tp::RING);
        let moving = !b.resting() || self.plat.auto.is_some() || held & keys != 0 || ringing;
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

    /// E: takes a way at either end, else opens the file stood at; in front of a house only, says that ↑ enters.
    pub(super) fn plat_interact(&mut self, cx: &mut Context<Self>) {
        if self.plat.transition.is_some() {
            return;
        }
        self.plat.pose = Some((crate::anim::now(), false));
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
        if self.plat.transition.is_some() {
            return;
        }
        self.plat.pose = Some((crate::anim::now(), false));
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
        let b = self.plat.body;
        if !b.grounded || b.y < GROUND - 0.01 {
            return false;
        }
        let part = self.plat.part;
        if (b.x - WAY_UP_X).abs() < WAY_REACH {
            if part > 0 {
                self.plat_show_part(part - 1, true, cx);
            } else {
                self.plat_parent(cx);
            }
            return true;
        }
        if (b.x - self.plat.level.way_on_x()).abs() < WAY_REACH {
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
            let n = self.plat.stacks.get(&item).map_or(0, Vec::len);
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

    /// Toggles the highlighted item in the selection.
    pub(super) fn plat_tag(&mut self, cx: &mut Context<Self>) {
        match self.plat_focus_item() {
            Some(item) => {
                self.plat_toggle(item);
                self.plat.pose = Some((crate::anim::now(), true));
            }
            None => self.plat_toast(t("plat.nothing_to_tag").to_owned(), cx),
        }
        cx.notify();
    }

    /// The context menu at `at`: of item `item` (selected first), or of the folder.
    pub(super) fn plat_context_menu(&mut self, item: Option<u32>, at: V2, cx: &mut Context<Self>) {
        match item {
            Some(item) if self.sel.is_selected(item) => self.sel.cursor = Some(item),
            Some(item) => {
                self.sel.clear();
                self.plat_toggle(item);
            }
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
