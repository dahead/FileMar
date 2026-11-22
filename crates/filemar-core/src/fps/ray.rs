//! Rays through a room's grid (digital differential analysis): from the player's position along one direction to
//! the first cell that is not floor. Every screen column casts one ray per frame.

use super::room::{Cell, Room};

/// Which kind of grid line a ray crossed when it hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// A line of constant `x` (a wall facing east or west).
    X,
    /// A line of constant `y` (a wall facing north or south).
    Y,
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    /// Distance along the view direction (not along the ray, so walls do not bulge).
    pub dist: f32,
    pub x: i32,
    pub y: i32,
    pub side: Side,
    /// Where across the wall face the ray hit (0..1, left to right as seen from the room).
    pub u: f32,
    pub cell: Cell,
}

/// Casts a ray from `(px, py)` along `(dx, dy)` (relative to a view direction of length 1), at most `max` cells.
pub fn cast(room: &Room, px: f32, py: f32, dx: f32, dy: f32, max: f32) -> Hit {
    let (mut x, mut y) = (px.floor() as i32, py.floor() as i32);
    let delta_x = if dx == 0.0 { f32::INFINITY } else { (1.0 / dx).abs() };
    let delta_y = if dy == 0.0 { f32::INFINITY } else { (1.0 / dy).abs() };
    let (step_x, mut side_x) =
        if dx < 0.0 { (-1, (px - x as f32) * delta_x) } else { (1, (x as f32 + 1.0 - px) * delta_x) };
    let (step_y, mut side_y) =
        if dy < 0.0 { (-1, (py - y as f32) * delta_y) } else { (1, (y as f32 + 1.0 - py) * delta_y) };
    loop {
        let side = if side_x < side_y {
            side_x += delta_x;
            x += step_x;
            Side::X
        } else {
            side_y += delta_y;
            y += step_y;
            Side::Y
        };
        let dist = match side {
            Side::X => side_x - delta_x,
            Side::Y => side_y - delta_y,
        };
        let cell = room.cell(x, y);
        if cell != Cell::Floor || dist > max {
            let mut u = match side {
                Side::X => py + dist * dy,
                Side::Y => px + dist * dx,
            };
            u -= u.floor();
            // Seen from the room every face runs left to right.
            if (side == Side::X && dx > 0.0) || (side == Side::Y && dy < 0.0) {
                u = 1.0 - u;
            }
            return Hit { dist: dist.max(1e-4), x, y, side, u, cell };
        }
    }
}
