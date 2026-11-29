//! The weapons: what the left button and the fire key do. The hand uses (opens the aimed file, walks through the
//! aimed door; second task: the aimed folder in a new tab), the selector toggles the selection (second: every file
//! around it), the beam gun reaches far and beams the player into the aimed folder or in front of the aimed file
//! (second: out to the parent folder), the grabber picks up and drops (second: drops as a move). The second task is
//! fired with Shift, Ctrl or Alt held. The mouse wheel and the keys 1 to 4 switch; the weapons show as a row of
//! slots at the bottom right.

use super::super::FileList;
use super::super::ListEvent;
use super::super::geom::{Rect, v2};
use super::super::text::{Align, Painter, Size};
use super::Fps;
use super::{Target, Then};
use crate::list::view_cx::{ViewMut, ViewRead};
use crate::shared::Shared;
use crate::theme::fps as tf;
use filemar_i18n::t;
use filemar_i18n::tr_mark;
use filemar_scenes::fps::Opening;
use filemar_scenes::fps::Weapon;
use gpui::Context;

/// A weapon's name and what it does, as message ids.
fn texts(w: Weapon) -> (&'static str, &'static str) {
    match w {
        Weapon::Hand => (tr_mark!("fps.weapon_hand"), tr_mark!("fps.weapon_hand_help")),
        Weapon::Selector => (tr_mark!("fps.weapon_selector"), tr_mark!("fps.weapon_selector_help")),
        Weapon::Beam => (tr_mark!("fps.weapon_beam"), tr_mark!("fps.weapon_beam_help")),
        Weapon::Grabber => (tr_mark!("fps.weapon_grabber"), tr_mark!("fps.weapon_grabber_help")),
    }
}

impl Fps {
    /// Fires the held weapon; `second` its second task.
    pub(super) fn fire_weapon(&mut self, vcx: &mut ViewMut<'_>, second: bool, cx: &mut Context<FileList>) {
        match self.arms.weapon {
            Weapon::Hand => {
                self.arms.fired = Some(crate::anim::now());
                if second {
                    self.hand_new_tab(vcx, cx);
                } else {
                    self.use_aimed(vcx, cx);
                }
            }
            Weapon::Selector => self.fire(vcx, second, cx),
            Weapon::Beam => self.beam(vcx, second, cx),
            Weapon::Grabber => {
                self.arms.fired = Some(crate::anim::now());
                self.pick_up(vcx, second, cx);
            }
        }
    }

    /// The aimed folder in a new tab.
    fn hand_new_tab(&mut self, vcx: &mut ViewMut<'_>, cx: &mut Context<FileList>) {
        if let Some(item) = self.aimed_item(&vcx.read())
            && vcx.core.listing().item(item).is_dir()
        {
            cx.emit(ListEvent::OpenInNewTab(vcx.item_path(item)));
        }
    }

    /// Takes weapon `w` (a message says what it does).
    pub(super) fn take_weapon(&mut self, w: Weapon, cx: &mut Context<FileList>) {
        if self.arms.weapon == w {
            return;
        }
        self.arms.weapon = w;
        let (name, help) = texts(w);
        self.toast(filemar_i18n::tf!("fps.weapon_taken", t(name), t(help)), cx);
        cx.notify();
    }

    /// The mouse wheel over the world: a notch switches to the next or the previous weapon.
    pub(super) fn wheel(&mut self, lines: f32, cx: &mut Context<FileList>) {
        self.arms.wheel += lines;
        if self.arms.wheel.abs() < 1.0 {
            return;
        }
        // Wheel up goes back in the order, wheel down forward, like the games.
        let steps = if self.arms.wheel > 0.0 { -1 } else { 1 };
        self.arms.wheel = 0.0;
        self.take_weapon(self.arms.weapon.cycled(steps), cx);
    }

    /// The beam gun: into the aimed folder or wing, in front of the aimed file, or (`second`) out to the parent.
    fn beam(&mut self, vcx: &mut ViewMut<'_>, second: bool, cx: &mut Context<FileList>) {
        if second {
            if vcx.core.place().parent(true).is_none() {
                self.toast(t("fps.top_level").to_owned(), cx);
                return cx.notify();
            }
            return self.start_beam(vcx, Then::Parent, cx);
        }
        let then = match self.aimed(&vcx.read()) {
            Some(Target::File(item)) => Some(Then::Teleport(vcx.core.content().item_ref(item))),
            Some(Target::Door(d)) => self.door_then(&vcx.read(), d as usize),
            None => None,
        };
        match then {
            Some(then) => self.start_beam(vcx, then, cx),
            None => {
                self.toast(t("fps.beam_no_target").to_owned(), cx);
                cx.notify();
            }
        }
    }

    /// Fires the beam; `then` happens when it arrives (at once with reduced motion).
    fn start_beam(&mut self, vcx: &mut ViewMut<'_>, then: Then, cx: &mut Context<FileList>) {
        let now = crate::anim::now();
        self.arms.fired = Some(now);
        self.steer.held = 0;
        if crate::anim::transitions_off(Shared::get(cx).settings()) {
            return self.then(vcx, then, cx);
        }
        self.steer.glide = None;
        self.arms.beam = Some((now, then));
        cx.notify();
    }

    /// The beam's strength this frame (1 just fired, 0 none); an arrived one was taken by `arrive`.
    pub(super) fn beam_strength(&self, now: f64) -> f32 {
        let Some((start, _)) = &self.arms.beam else { return 0.0 };
        1.0 - ((now - start) as f32 / tf::BEAM).clamp(0.0, 1.0)
    }

    /// What going through door `d` of the room leads to (`None`: a way back with nothing behind it).
    pub(super) fn door_then(&self, vcx: &ViewRead<'_>, d: usize) -> Option<Then> {
        Some(match self.level.room.doors().get(d)?.opening {
            Opening::Exit => Then::Parent,
            Opening::Back => Then::Wing(self.level.plan.wings[self.level.wing as usize].parent?),
            Opening::Wing(w) => Then::Wing(w),
            Opening::Folder(i) => Then::Enter(vcx.item_path(i)),
        })
    }

    /// The weapons as numbered slots above the status bar's right end, the held one lit.
    pub(super) fn paint_arms(&self, vcx: &ViewRead<'_>, pt: &mut Painter, bar_top: f32) {
        let (fill, color, dim) = self.label_colors(pt.cx);
        let y = bar_top - tf::SLOT_GAP - tf::SLOT / 2.0;
        let mut right = self.paint.area.right() - tf::HUD_PAD;
        for w in Weapon::ALL.into_iter().rev() {
            let held = w == self.arms.weapon;
            let label = format!("{}  {}", w.index() + 1, t(texts(w).0));
            let text = if held { color } else { dim };
            let width = f32::from(pt.shape(&label, Size::Small, text).width()) + 2.0 * tf::PLATE_PAD;
            let r = Rect::from_min_size(v2(right - width, y - tf::SLOT / 2.0), v2(width, tf::SLOT));
            let bg = if held { crate::theme::mix(vcx.core.palette().accent, tf::PLATE_SOLID, 0.45) } else { fill };
            pt.rect(r, tf::PLATE_RADIUS, bg);
            pt.text(v2(r.left() + tf::PLATE_PAD, y), Align::Left, &label, Size::Small, text);
            right = r.left() - tf::SLOT_GAP;
        }
    }
}
