//! The weapons: what the left button and the fire key do. The hand uses (opens the aimed file, walks through the
//! aimed door; second task: the aimed folder in a new tab), the selector toggles the selection (second: every file
//! around it), the beam gun reaches far and beams the player into the aimed folder or in front of the aimed file
//! (second: out to the parent folder), the grabber picks up and drops (second: drops as a move). The second task is
//! fired with Shift, Ctrl or Alt held. The mouse wheel and the keys 1 to 4 switch; the weapons show as a row of
//! slots at the bottom right.

use super::hud::FpsHud;
use super::labels::label_colors;
use super::{Fps, Target, Then};
use crate::model::{Task, Weapon};
use crate::theme as tf;
use filemar_fs::listing::ItemIx;
use filemar_i18n::t;
use filemar_i18n::tr_mark;
use filemar_ui_base::geom::{Rect, v2};
use filemar_ui_base::text::{Align, Painter, Size};
use filemar_view::explore::plate::Plate;
use filemar_view::view_cx::ViewEvent;
use filemar_view::view_cx::{ViewMut, ViewRead};
use gpui::App;

/// The beam gun's beam on its way: when it was fired and what happens when it arrives.
pub(crate) struct Beam {
    fired: f64,
    pub(crate) then: Then,
}

impl Beam {
    /// How much of its way the beam has gone at `now` (0 to 1).
    fn progress(&self, now: f64) -> f32 {
        ((now - self.fired) as f32 / tf::BEAM).clamp(0.0, 1.0)
    }

    pub(crate) fn arrived(&self, now: f64) -> bool {
        self.progress(now) >= 1.0
    }
}

/// The held weapon, the wheel's turn not yet used for a switch, the beam on its way, what the crosshair is on, and
/// when the weapon last fired.
#[derive(Default)]
pub(crate) struct Arms {
    pub(crate) weapon: Weapon,
    wheel: f32,
    pub(crate) beam: Option<Beam>,
    pub(crate) aim: Option<Target>,
    pub(crate) fired: Option<f64>,
}

/// A weapon's name and what it does, as message ids.
struct WeaponTexts {
    name: &'static str,
    help: &'static str,
}

fn texts(w: Weapon) -> WeaponTexts {
    let (name, help) = match w {
        Weapon::Hand => (tr_mark!("fps.weapon_hand"), tr_mark!("fps.weapon_hand_help")),
        Weapon::Selector => (tr_mark!("fps.weapon_selector"), tr_mark!("fps.weapon_selector_help")),
        Weapon::Beam => (tr_mark!("fps.weapon_beam"), tr_mark!("fps.weapon_beam_help")),
        Weapon::Grabber => (tr_mark!("fps.weapon_grabber"), tr_mark!("fps.weapon_grabber_help")),
    };
    WeaponTexts { name, help }
}

/// The aimed folder (`aimed`) in a new tab.
pub(crate) fn open_in_new_tab(vcx: &mut ViewMut<'_>, aimed: Option<ItemIx>) {
    if let Some(item) = aimed
        && vcx.core.listing().item(item).is_dir()
        && let Some(place) = vcx.item_place(item)
    {
        vcx.emit(ViewEvent::OpenInNewTab(place));
    }
}

impl Fps {
    /// Fires the held weapon's `task`.
    pub(crate) fn fire_weapon(&mut self, vcx: &mut ViewMut<'_>, task: Task, cx: &mut App) {
        let weapon = self.arms.weapon;
        if weapon != Weapon::Beam {
            self.arms.fired = Some(filemar_ui_base::anim::now());
        }
        match weapon {
            Weapon::Hand => match task {
                Task::Primary => self.use_aimed(vcx, cx),
                Task::Second => open_in_new_tab(vcx, self.level.aimed_item(&vcx.read(), self.arms.aim)),
            },
            Weapon::Selector => {
                let target = self.level.aimed(&vcx.read(), self.arms.aim);
                super::act::select(vcx, &self.level, target, task, &mut self.screen);
            }
            Weapon::Beam => self.beam(vcx, task, cx),
            Weapon::Grabber => {
                let aimed = self.level.aimed_item(&vcx.read(), self.arms.aim);
                self.pack.pick_up(vcx, aimed, task.drop_mode(), &mut self.screen);
            }
        }
    }

    /// The beam gun: into the aimed folder or wing, in front of the aimed file, or (second task) out to the parent.
    /// The target is reached when the beam arrives (at once with reduced motion).
    fn beam(&mut self, vcx: &mut ViewMut<'_>, task: Task, cx: &mut App) {
        let then = match task {
            Task::Second => {
                if vcx.core.parent(true).is_none() {
                    self.screen.toast(vcx, t("fps.top_level").to_owned());
                    return vcx.notify();
                }
                Then::Parent
            }
            Task::Primary => {
                let then = match self.level.aimed(&vcx.read(), self.arms.aim) {
                    Some(Target::File(item)) => Some(Then::Teleport(vcx.core.content().item_ref(item))),
                    Some(Target::Door(d)) => {
                        let opening = self.level.room.door(d).map(|door| door.opening);
                        opening.and_then(|o| self.level.door_then(&vcx.read(), o))
                    }
                    None => None,
                };
                let Some(then) = then else {
                    self.screen.toast(vcx, t("fps.beam_no_target").to_owned());
                    return vcx.notify();
                };
                then
            }
        };
        let now = filemar_ui_base::anim::now();
        self.arms.fired = Some(now);
        self.steer.held.clear();
        if filemar_ui_base::anim::transitions_off(vcx.host().settings(cx)) {
            return self.then(vcx, then);
        }
        self.steer.walk = None;
        self.arms.beam = Some(Beam { fired: now, then });
        vcx.notify();
    }
}

impl Arms {
    /// Takes weapon `w` (a message says what it does).
    pub(crate) fn take(&mut self, vcx: &mut ViewMut<'_>, w: Weapon, hud: &mut FpsHud) {
        if self.weapon == w {
            return;
        }
        self.weapon = w;
        let WeaponTexts { name, help } = texts(w);
        hud.toast(vcx, filemar_i18n::tf!("fps.weapon_taken", t(name), t(help)));
        vcx.notify();
    }

    /// The mouse wheel over the world: a notch switches to the next or the previous weapon.
    pub(crate) fn switch(&mut self, vcx: &mut ViewMut<'_>, lines: f32, hud: &mut FpsHud) {
        self.wheel += lines;
        if self.wheel.abs() < 1.0 {
            return;
        }
        // Wheel up goes back in the order, wheel down forward, like the games.
        let steps = if self.wheel > 0.0 { -1 } else { 1 };
        self.wheel = 0.0;
        self.take(vcx, self.weapon.cycled(steps), hud);
    }

    /// The beam's strength this frame (1 just fired, 0 none); an arrived one was taken by `advance`.
    pub(crate) fn beam_strength(&self, now: f64) -> f32 {
        self.beam.as_ref().map_or(0.0, |beam| 1.0 - beam.progress(now))
    }

    /// The weapons as numbered slots above the status bar's right end (in `area`), the held one lit.
    pub(crate) fn paint_arms(&self, vcx: &ViewRead<'_>, pt: &mut Painter, area: Rect, bar_top: f32) {
        let Plate { fill, text: color, dim } = label_colors(vcx.host().settings(pt.cx));
        let y = bar_top - tf::SLOT_GAP - tf::SLOT / 2.0;
        let mut right = area.right() - tf::HUD_PAD;
        for w in Weapon::ALL.into_iter().rev() {
            let held = w == self.weapon;
            let label = format!("{}  {}", w.number(), t(texts(w).name));
            let text = if held { color } else { dim };
            let width = f32::from(pt.shape(&label, Size::Small, text).width()) + 2.0 * tf::PLATE_PAD;
            let r = Rect::from_min_size(v2(right - width, y - tf::SLOT / 2.0), v2(width, tf::SLOT));
            let bg =
                if held { filemar_ui_base::theme::mix(vcx.core.palette().accent, tf::PLATE_SOLID, 0.45) } else { fill };
            pt.rect(r, tf::PLATE_RADIUS, bg);
            pt.text(v2(r.left() + tf::PLATE_PAD, y), Align::Left, &label, Size::Small, text);
            right = r.left() - tf::SLOT_GAP;
        }
    }
}
