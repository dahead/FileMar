//! Rays through a room's grid (digital differential analysis): from the player's position along one direction,
//! cell boundary by cell boundary. [`March`] yields every boundary crossed (the renderer draws the floors, steps and
//! ceilings in between), [`cast`] goes on to the first cell that is not floor.

use super::room::{Cell, Room};

/// Which kind of grid line a ray crossed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// A line of constant `x` (a wall facing east or west).
    X,
    /// A line of constant `y` (a wall facing north or south).
    Y,
}

/// A boundary the ray crossed: into cell `(x, y)` at distance `dist`.
#[derive(Clone, Copy, Debug)]
pub struct Crossing {
    /// Distance along the view direction (not along the ray, so walls do not bulge).
    pub dist: f32,
    pub x: i32,
    pub y: i32,
    pub side: Side,
    /// Where across the face the ray crossed (0..1, left to right as seen from the ray's side).
    pub u: f32,
}

/// The crossings of a ray from `(px, py)` along `(dx, dy)` (relative to a view direction of length 1).
pub struct March {
    x: i32,
    y: i32,
    step_x: i32,
    step_y: i32,
    side_x: f32,
    side_y: f32,
    delta_x: f32,
    delta_y: f32,
    px: f32,
    py: f32,
    dx: f32,
    dy: f32,
}

impl March {
    pub fn new(px: f32, py: f32, dx: f32, dy: f32) -> Self {
        let (x, y) = (px.floor() as i32, py.floor() as i32);
        let delta_x = if dx == 0.0 { f32::INFINITY } else { (1.0 / dx).abs() };
        let delta_y = if dy == 0.0 { f32::INFINITY } else { (1.0 / dy).abs() };
        let (step_x, side_x) =
            if dx < 0.0 { (-1, (px - x as f32) * delta_x) } else { (1, (x as f32 + 1.0 - px) * delta_x) };
        let (step_y, side_y) =
            if dy < 0.0 { (-1, (py - y as f32) * delta_y) } else { (1, (y as f32 + 1.0 - py) * delta_y) };
        March { x, y, step_x, step_y, side_x, side_y, delta_x, delta_y, px, py, dx, dy }
    }
}

impl Iterator for March {
    type Item = Crossing;

    #[inline]
    fn next(&mut self) -> Option<Crossing> {
        let side = if self.side_x < self.side_y {
            self.side_x += self.delta_x;
            self.x += self.step_x;
            Side::X
        } else {
            self.side_y += self.delta_y;
            self.y += self.step_y;
            Side::Y
        };
        let dist = match side {
            Side::X => self.side_x - self.delta_x,
            Side::Y => self.side_y - self.delta_y,
        };
        let mut u = match side {
            Side::X => self.py + dist * self.dy,
            Side::Y => self.px + dist * self.dx,
        };
        u -= u.floor();
        // Seen from the ray's side every face runs left to right.
        if (side == Side::X && self.dx > 0.0) || (side == Side::Y && self.dy < 0.0) {
            u = 1.0 - u;
        }
        Some(Crossing { dist: dist.max(1e-4), x: self.x, y: self.y, side, u })
    }
}

/// The first cell along the ray that is not floor (at most `max` cells away).
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub at: Crossing,
    pub cell: Cell,
}

/// Casts a ray from `(px, py)` along `(dx, dy)` to the first wall or door, at most `max` cells.
pub fn cast(room: &Room, px: f32, py: f32, dx: f32, dy: f32, max: f32) -> Hit {
    for at in March::new(px, py, dx, dy) {
        let cell = room.cell(at.x, at.y);
        if cell != Cell::Floor || at.dist > max {
            return Hit { at, cell };
        }
    }
    unreachable!("a march never ends")
}
