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
use super::{Target, Then};
use crate::shared::Shared;
use crate::theme::fps as tf;
use filemar_core::fps::room::Opening;
use filemar_core::fps::weapon::Weapon;
use filemar_core::i18n::t;
use filemar_core::tr_mark;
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

impl FileList {
    /// Fires the held weapon; `second` its second task.
    pub(super) fn fps_fire_weapon(&mut self, second: bool, cx: &mut Context<Self>) {
        match self.views.fps.weapon {
            Weapon::Hand => {
                self.views.fps.fired = Some(crate::anim::now());
                if second {
                    self.fps_hand_new_tab(cx);
                } else {
                    self.fps_use(cx);
                }
            }
            Weapon::Selector => self.fps_fire(second, cx),
            Weapon::Beam => self.fps_beam(second, cx),
            Weapon::Grabber => {
                self.views.fps.fired = Some(crate::anim::now());
                self.fps_pick_up(second, cx);
            }
        }
    }

    /// The aimed folder in a new tab.
    fn fps_hand_new_tab(&mut self, cx: &mut Context<Self>) {
        if let Some(item) = self.views.fps.aim.and_then(|t| self.fps_target_item(t))
            && self.core.listing.item(item as usize).is_dir()
        {
            cx.emit(ListEvent::OpenInNewTab(self.item_path(item as usize)));
        }
    }

    /// Takes weapon `w` (a message says what it does).
    pub(super) fn fps_take_weapon(&mut self, w: Weapon, cx: &mut Context<Self>) {
        if self.views.fps.weapon == w {
            return;
        }
        self.views.fps.weapon = w;
        let (name, help) = texts(w);
        self.fps_toast(filemar_core::tf!("fps.weapon_taken", t(name), t(help)), cx);
        cx.notify();
    }

    /// The mouse wheel over the world: a notch switches to the next or the previous weapon.
    pub(super) fn fps_wheel(&mut self, lines: f32, cx: &mut Context<Self>) {
        self.views.fps.wheel += lines;
        if self.views.fps.wheel.abs() < 1.0 {
            return;
        }
        // Wheel up goes back in the order, wheel down forward, like the games.
        let steps = if self.views.fps.wheel > 0.0 { -1 } else { 1 };
        self.views.fps.wheel = 0.0;
        self.fps_take_weapon(self.views.fps.weapon.cycled(steps), cx);
    }

    /// The beam gun: into the aimed folder or wing, in front of the aimed file, or (`second`) out to the parent.
    fn fps_beam(&mut self, second: bool, cx: &mut Context<Self>) {
        if second {
            if filemar_core::virtual_folder::parent(&self.core.folder, true).is_none() {
                self.fps_toast(t("fps.top_level").to_owned(), cx);
                return cx.notify();
            }
            return self.fps_start_beam(Then::Parent, cx);
        }
        let then = match self.views.fps.aim {
            Some(Target::File(item)) => Some(Then::Teleport(item)),
            Some(Target::Door(d)) => self.fps_door_then(d as usize),
            None => None,
        };
        match then {
            Some(then) => self.fps_start_beam(then, cx),
            None => {
                self.fps_toast(t("fps.beam_no_target").to_owned(), cx);
                cx.notify();
            }
        }
    }

    /// Fires the beam; `then` happens when it arrives (at once with reduced motion).
    fn fps_start_beam(&mut self, then: Then, cx: &mut Context<Self>) {
        let now = crate::anim::now();
        self.views.fps.fired = Some(now);
        self.views.fps.held = 0;
        if crate::anim::transitions_off(&Shared::get(cx).settings) {
            return self.fps_then(then, cx);
        }
        self.views.fps.glide = None;
        self.views.fps.beam = Some((now, then));
        cx.notify();
    }

    /// The beam's strength this frame (1 just fired, 0 none); when it has arrived, what it was fired for happens.
    pub(super) fn fps_beam_frame(&mut self, now: f64, cx: &mut Context<Self>) -> f32 {
        let Some((start, _)) = &self.views.fps.beam else { return 0.0 };
        let k = ((now - start) as f32 / tf::BEAM).clamp(0.0, 1.0);
        if k < 1.0 {
            return 1.0 - k;
        }
        if let Some((_, then)) = self.views.fps.beam.take() {
            self.fps_then(then, cx);
        }
        0.0
    }

    /// What going through door `d` of the room leads to (`None`: a way back with nothing behind it).
    pub(super) fn fps_door_then(&self, d: usize) -> Option<Then> {
        Some(match self.views.fps.room.doors.get(d)?.opening {
            Opening::Exit => Then::Parent,
            Opening::Back => Then::Wing(self.views.fps.plan.wings[self.views.fps.wing as usize].parent?),
            Opening::Wing(w) => Then::Wing(w),
            Opening::Folder(i) => Then::Enter(self.item_path(i as usize)),
        })
    }

    /// The weapons as numbered slots above the status bar's right end, the held one lit.
    pub(super) fn fps_paint_arms(&self, pt: &mut Painter, bar_top: f32) {
        let (fill, color, dim) = self.fps_label_colors(pt.cx);
        let y = bar_top - tf::SLOT_GAP - tf::SLOT / 2.0;
        let mut right = self.views.fps.area.right() - tf::HUD_PAD;
        for w in Weapon::ALL.into_iter().rev() {
            let held = w == self.views.fps.weapon;
            let label = format!("{}  {}", w.index() + 1, t(texts(w).0));
            let text = if held { color } else { dim };
            let width = f32::from(pt.shape(&label, Size::Small, text).width()) + 2.0 * tf::PLATE_PAD;
            let r = Rect::from_min_size(v2(right - width, y - tf::SLOT / 2.0), v2(width, tf::SLOT));
            let bg = if held { crate::theme::mix(self.core.palette.accent, tf::PLATE_SOLID, 0.45) } else { fill };
            pt.rect(r, tf::PLATE_RADIUS, bg);
            pt.text(v2(r.left() + tf::PLATE_PAD, y), Align::Left, &label, Size::Small, text);
            right = r.left() - tf::SLOT_GAP;
        }
    }
}
