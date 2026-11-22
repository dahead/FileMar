//! The player: position, heading and vertical look, moved with collision against walls and doors (sliding along
//! them like the classic games), and the glide that walks the player somewhere by itself (out of the room).

use super::room::Room;
use std::f32::consts::{PI, TAU};

/// The player's radius (cells): how close a wall can come.
const RADIUS: f32 = 0.24;
/// How far up or down the view can look (fraction of half the screen height).
pub const PITCH_MAX: f32 = 0.6;

#[derive(Clone, Copy, Debug, Default)]
pub struct Player {
    pub x: f32,
    pub y: f32,
    /// Heading in radians: 0 east, increasing clockwise (towards south).
    pub angle: f32,
    /// Vertical look, -[`PITCH_MAX`]..[`PITCH_MAX`] (positive: up).
    pub pitch: f32,
    /// Distance walked (cells), for the head bob.
    pub walked: f32,
}

impl Player {
    pub fn at(x: f32, y: f32, angle: f32) -> Self {
        Player { x, y, angle, ..Default::default() }
    }

    pub fn dir(&self) -> (f32, f32) {
        (self.angle.cos(), self.angle.sin())
    }

    pub fn turn(&mut self, by: f32) {
        self.angle = (self.angle + by).rem_euclid(TAU);
    }

    pub fn look(&mut self, by: f32) {
        self.pitch = (self.pitch + by).clamp(-PITCH_MAX, PITCH_MAX);
    }

    /// Moves `forward` and `right` cells (relative to the heading), sliding along walls.
    pub fn walk(&mut self, room: &Room, forward: f32, right: f32) {
        let (dx, dy) = self.dir();
        let (mx, my) = (dx * forward - dy * right, dy * forward + dx * right);
        let (x0, y0) = (self.x, self.y);
        let nx = self.x + mx;
        if !blocked(room, nx, self.y) {
            self.x = nx;
        }
        let ny = self.y + my;
        if !blocked(room, self.x, ny) {
            self.y = ny;
        }
        self.walked += ((self.x - x0).powi(2) + (self.y - y0).powi(2)).sqrt();
    }

    /// Keeps the player on the floor of `room` (a room that changed size around them).
    pub fn keep_inside(&mut self, room: &Room) {
        self.x = self.x.clamp(1.0 + RADIUS, room.w as f32 - 1.0 - RADIUS);
        self.y = self.y.clamp(1.0 + RADIUS, room.h as f32 - 1.0 - RADIUS);
    }

    /// The heading towards `(x, y)`.
    pub fn heading_to(&self, x: f32, y: f32) -> f32 {
        (y - self.y).atan2(x - self.x).rem_euclid(TAU)
    }
}

/// Whether a player standing at `(x, y)` would overlap a solid cell.
fn blocked(room: &Room, x: f32, y: f32) -> bool {
    let (x0, x1) = ((x - RADIUS).floor() as i32, (x + RADIUS).floor() as i32);
    let (y0, y1) = ((y - RADIUS).floor() as i32, (y + RADIUS).floor() as i32);
    (y0..=y1).any(|cy| (x0..=x1).any(|cx| room.solid(cx, cy)))
}

/// The shortest signed turn from angle `a` to angle `b`.
pub fn turn_between(a: f32, b: f32) -> f32 {
    let d = (b - a).rem_euclid(TAU);
    if d > PI { d - TAU } else { d }
}

/// A walk the view makes by itself: from a pose to a pose over `duration` seconds, eased out.
#[derive(Clone, Copy, Debug)]
pub struct Glide {
    pub from: (f32, f32, f32),
    pub to: (f32, f32, f32),
    pub start: f64,
    pub duration: f32,
}

impl Glide {
    /// The pose at time `now` and whether the glide is done.
    pub fn at(&self, now: f64) -> ((f32, f32, f32), bool) {
        let t = if self.duration <= 0.0 { 1.0 } else { (((now - self.start) as f32) / self.duration).clamp(0.0, 1.0) };
        let e = 1.0 - (1.0 - t) * (1.0 - t);
        let (a, b) = (self.from, self.to);
        let angle = a.2 + turn_between(a.2, b.2) * e;
        ((a.0 + (b.0 - a.0) * e, a.1 + (b.1 - a.1) * e, angle), t >= 1.0)
    }
}
