//! The player: position, height, heading and vertical look, moved with collision against walls, doors and ledges
//! too high to step up (sliding along them like the classic games); the feet follow the floor, climbing a step or
//! dropping down a ledge smoothly. The glide walks the player somewhere by itself (out of the room).

use super::room::{Pose, Room};
use std::f32::consts::{PI, TAU};

/// The player's radius (cells): how close a wall can come.
const RADIUS: f32 = 0.24;
/// How far up or down the view can look (fraction of half the screen height).
pub(super) const PITCH_MAX: f32 = 0.6;
/// The eye over the feet (wall heights).
pub(crate) const EYE: f32 = 0.5;
/// The highest step the player climbs, and the least room between floor and ceiling to walk through.
const STEP_UP: f32 = 0.3;
const HEADROOM: f32 = 0.7;
/// How fast the feet follow the floor (per second; higher is quicker).
const SETTLE: f32 = 14.0;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Player {
    x: f32,
    y: f32,
    /// The height of the feet.
    z: f32,
    /// Heading in radians: 0 east, increasing clockwise (towards south).
    angle: f32,
    /// Vertical look, -[`PITCH_MAX`]..[`PITCH_MAX`] (positive: up).
    pitch: f32,
    /// Distance walked (cells), for the head bob.
    walked: f32,
}

impl Player {
    pub(crate) fn x(&self) -> f32 {
        self.x
    }

    pub(crate) fn y(&self) -> f32 {
        self.y
    }

    pub(crate) fn z(&self) -> f32 {
        self.z
    }

    pub(crate) fn angle(&self) -> f32 {
        self.angle
    }

    pub(crate) fn pitch(&self) -> f32 {
        self.pitch
    }

    pub(crate) fn walked(&self) -> f32 {
        self.walked
    }

    /// A player standing on the floor of `room` in `pose`.
    pub(crate) fn at(room: &Room, pose: Pose) -> Self {
        let Pose { x, y, angle } = pose;
        Player { x, y, z: room.ground(x, y), angle, ..Default::default() }
    }

    pub(crate) fn pose(&self) -> Pose {
        Pose { x: self.x, y: self.y, angle: self.angle }
    }

    /// The height of the eye.
    pub(crate) fn eye(&self) -> f32 {
        self.z + EYE
    }

    /// Lets the feet follow the floor for `dt` seconds (all at once when `dt` is 0).
    pub(crate) fn settle(&mut self, room: &Room, dt: f32) {
        let ground = room.ground(self.x, self.y);
        let k = if dt <= 0.0 { 1.0 } else { 1.0 - (-SETTLE * dt).exp() };
        self.z += (ground - self.z) * k;
        if (ground - self.z).abs() < 0.002 {
            self.z = ground;
        }
    }

    pub(crate) fn dir(&self) -> (f32, f32) {
        (self.angle.cos(), self.angle.sin())
    }

    /// Moves into `pose` (a glide), counting the distance as walked (for the head bob).
    pub(crate) fn glide_to(&mut self, pose: Pose) {
        let Pose { x, y, angle } = pose;
        self.walked += ((x - self.x).powi(2) + (y - self.y).powi(2)).sqrt();
        (self.x, self.y, self.angle) = (x, y, angle);
    }

    pub(crate) fn turn(&mut self, by: f32) {
        self.angle = (self.angle + by).rem_euclid(TAU);
    }

    pub(crate) fn look(&mut self, by: f32) {
        self.pitch = (self.pitch + by).clamp(-PITCH_MAX, PITCH_MAX);
    }

    /// Moves `forward` and `right` cells (relative to the heading), sliding along walls.
    pub(crate) fn walk(&mut self, room: &Room, forward: f32, right: f32) {
        let (dx, dy) = self.dir();
        let (mx, my) = (dx * forward - dy * right, dy * forward + dx * right);
        let (x0, y0) = (self.x, self.y);
        let nx = self.x + mx;
        if !blocked(room, nx, self.y, self.z) {
            self.x = nx;
        }
        let ny = self.y + my;
        if !blocked(room, self.x, ny, self.z) {
            self.y = ny;
        }
        self.walked += ((self.x - x0).powi(2) + (self.y - y0).powi(2)).sqrt();
    }

    /// Keeps the player on the floor of `room` (a room that changed size around them).
    pub(crate) fn keep_inside(&mut self, room: &Room) {
        self.x = self.x.clamp(1.0 + RADIUS, room.w() as f32 - 1.0 - RADIUS);
        self.y = self.y.clamp(1.0 + RADIUS, room.h() as f32 - 1.0 - RADIUS);
    }
}

/// Whether a player with the feet at `z` standing at `(x, y)` would overlap a solid cell, a floor too high to step
/// up to or a ceiling too low.
fn blocked(room: &Room, x: f32, y: f32, z: f32) -> bool {
    let (x0, x1) = ((x - RADIUS).floor() as i32, (x + RADIUS).floor() as i32);
    let (y0, y1) = ((y - RADIUS).floor() as i32, (y + RADIUS).floor() as i32);
    (y0..=y1).any(|cy| {
        (x0..=x1).any(|cx| {
            let floor = room.floor_at(cx, cy);
            room.solid(cx, cy) || floor > z + STEP_UP || room.ceiling_at(cx, cy) - floor.max(z) < HEADROOM
        })
    })
}

/// The shortest signed turn from angle `a` to angle `b`.
pub(crate) fn turn_between(a: f32, b: f32) -> f32 {
    let d = (b - a).rem_euclid(TAU);
    if d > PI { d - TAU } else { d }
}

/// A walk the view makes by itself: from a pose to a pose over `duration` seconds, eased out.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Glide {
    pub from: Pose,
    pub to: Pose,
    pub start: f64,
    pub duration: f32,
}

impl Glide {
    /// How much of the glide's time has passed at `now` (0 to 1).
    fn progress(&self, now: f64) -> f32 {
        if self.duration <= 0.0 { 1.0 } else { (((now - self.start) as f32) / self.duration).clamp(0.0, 1.0) }
    }

    /// The pose at time `now`.
    pub(crate) fn pose_at(&self, now: f64) -> Pose {
        let t = self.progress(now);
        let e = 1.0 - (1.0 - t) * (1.0 - t);
        let (a, b) = (self.from, self.to);
        Pose { x: a.x + (b.x - a.x) * e, y: a.y + (b.y - a.y) * e, angle: a.angle + turn_between(a.angle, b.angle) * e }
    }

    /// Whether the glide has arrived at `now`.
    pub(crate) fn done(&self, now: f64) -> bool {
        self.progress(now) >= 1.0
    }
}
