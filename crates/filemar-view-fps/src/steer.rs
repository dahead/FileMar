//! The player and how they move: walking and turning while keys are held (Shift runs), looking with the mouse,
//! gliding through a door or out of the room (skipped with reduced motion), and where they stand when the room
//! changes.

use super::Then;
use super::input::Look;
use super::level::Placement;
use crate::model::{Action, Glide, Opening, Player, Room};
use crate::theme as tf;
use filemar_core::keys::Key;
use filemar_fs::listing::ItemIx;
use filemar_ui_base::keys::Pressed;
use filemar_view::explore::keys::{ActionSet, ExploreAction};
use filemar_view::view_cx::ViewMut;
use gpui::{App, Keystroke};

/// The player and how it moves: a glide on its way and what follows it, the bits of the held walking and turning
/// actions, whether Shift runs, when the last frame moved the player (`None`: standing still), the mouse look.
#[derive(Default)]
pub(crate) struct Steering {
    pub(crate) player: Player,
    pub(crate) glide: Option<(Glide, Then)>,
    pub(crate) held: ActionSet<Action>,
    pub(crate) run: bool,
    last: Option<f64>,
    pub(crate) look: Look,
}

impl Steering {
    /// Glides the player to `(x, y)` looking along `angle`, then does `then`.
    pub(crate) fn walk_to(
        &mut self,
        vcx: &mut ViewMut<'_>,
        (x, y, angle): (f32, f32, f32),
        duration: std::time::Duration,
        then: Then,
        cx: &mut App,
    ) {
        let d = filemar_ui_base::anim::duration(duration, vcx.host().settings(cx));
        let p = self.player;
        let glide = Glide {
            from: (p.x(), p.y(), p.angle()),
            to: (x, y, angle),
            start: filemar_ui_base::anim::now(),
            duration: d,
        };
        self.glide = Some((glide, then));
        self.held.clear();
        vcx.notify();
    }

    /// Turns and tilts the view by a pointer movement of `(dx, dy)` pixels.
    pub(crate) fn turn_by(&mut self, vcx: &mut ViewMut<'_>, dx: f32, dy: f32, cx: &mut App) {
        let s = super::PREFS.get(&vcx.host().settings(cx).views);
        let k = tf::MOUSE_TURN * s.mouse_speed.clamp(1, 10) as f32 / 5.0;
        let dy = if s.invert_y { -dy } else { dy };
        self.player.turn(dx * k);
        self.player.look(-dy * k * 1.2);
        vcx.notify();
    }

    /// A key went up: a held walking or turning action ends.
    pub(crate) fn release_key(&mut self, ks: &Keystroke, settings: &filemar_core::settings::Settings) {
        if let Some(action) = Key::of(ks).and_then(|key| super::PREFS.get(&settings.views).keys.action(key))
            && action.held()
        {
            self.held.remove(action);
        }
    }

    /// Moves the player along the running glide to where it is at `now`.
    pub(crate) fn glide_to(&mut self, now: f64, room: &Room) {
        let dt = self.last.map_or(0.0, |t| ((now - t) as f32).min(tf::STEP_MAX));
        let Some((glide, _)) = &self.glide else { return };
        let ((x, y, angle), _) = glide.at(now);
        self.player.glide_to(x, y, angle);
        self.player.settle(room, dt);
        self.last = Some(now);
    }

    /// Moves the player for the time since the last frame; returns whether the next frame moves on.
    pub(crate) fn step(&mut self, now: f64, room: &Room) -> bool {
        let dt = self.last.map_or(0.0, |t| ((now - t) as f32).min(tf::STEP_MAX));
        if self.glide.is_some() {
            self.glide_to(now, room);
            return true;
        }
        let held = |a: Action| if self.held.contains(a) { 1.0 } else { 0.0 };
        let forward = held(Action::Forward) - held(Action::Back);
        let right = held(Action::StrafeRight) - held(Action::StrafeLeft);
        let turn = held(Action::TurnRight) - held(Action::TurnLeft);
        let ground = room.ground(self.player.x(), self.player.y());
        if forward == 0.0 && right == 0.0 && turn == 0.0 && self.player.z() == ground {
            self.last = None;
            return false;
        }
        let speed = tf::WALK_SPEED * if self.run { tf::RUN_FACTOR } else { 1.0 } * dt;
        let norm = if forward != 0.0 && right != 0.0 { std::f32::consts::FRAC_1_SQRT_2 } else { 1.0 };
        self.player.walk(room, forward * speed * norm, right * speed * norm);
        self.player.turn(turn * tf::TURN_SPEED * dt);
        self.player.settle(room, dt);
        self.last = Some(now);
        true
    }

    /// Puts the player where the changed room wants them.
    pub(crate) fn place(&mut self, room: &Room, place: Placement) {
        match place {
            Placement::Arrive(door) => {
                let d = room.doors()[door];
                let (x, y) = d.front(0.7);
                self.player = Player::at(room, x, y, d.facing() + std::f32::consts::PI);
            }
            Placement::Spawn => self.player = Player::at(room, room.spawn().0, room.spawn().1, room.spawn().2),
            Placement::Keep => {
                self.player.keep_inside(room);
                self.player.settle(room, 0.0);
            }
        }
    }

    /// Puts the player in front of `item` (a file on its spot, or a folder's door), if the room holds it.
    pub(crate) fn face(&mut self, room: &Room, item: ItemIx) {
        if let Some(s) = room.spot_of(item).map(|s| room.spots()[s]) {
            let (x, y, angle) = room.view_of(&s);
            self.player = Player::at(room, x, y, angle);
        } else if let Some(d) = room.door_of(Opening::Folder(item)).map(|d| room.doors()[d]) {
            let (x, y) = d.front(1.3);
            self.player = Player::at(room, x, y, d.facing());
        }
    }
}
