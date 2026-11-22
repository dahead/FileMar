//! The character's movement, forgiving like the good platformers: a jump still works a moment after running off a
//! ledge (coyote time) and when pressed a moment before landing (jump buffering), letting go early makes it lower,
//! the highest jump clears a ledge with room to spare, ledges are passed from below and dropped through with Down,
//! and nothing hurts. Units are tiles and seconds, `y` grows downwards (the feet's height).

use super::level::{GROUND, Level};

/// Walking and running speed, and how fast the speed follows the keys on the ground and in the air.
pub const WALK: f32 = 7.0;
pub const RUN: f32 = 11.5;
const ACCEL_GROUND: f32 = 70.0;
const ACCEL_AIR: f32 = 45.0;
/// Gravity, the highest jump (tiles; a ledge is 3 up), the fastest fall, and the speed kept when the jump key is
/// let go while rising.
const GRAVITY: f32 = 62.0;
pub const JUMP_HEIGHT: f32 = 4.3;
const FALL_MAX: f32 = 26.0;
const CUT: f32 = 0.45;
/// How long a jump still works after leaving the floor, and how long a press waits for the floor.
const COYOTE: f32 = 0.1;
const BUFFER: f32 = 0.13;
/// How long ledges are passed after dropping through one.
const DROP: f32 = 0.22;
/// Half the character's width: how close it comes to the level's ends.
pub const HALF_W: f32 = 0.4;

/// What the keys (or the auto-walk) ask for this step.
#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    /// -1 left, 0 none, 1 right.
    pub dir: f32,
    pub run: bool,
    pub jump_held: bool,
    /// The jump key went down since the last step.
    pub jump_pressed: bool,
    /// Down went down since the last step (drops through a ledge).
    pub drop: bool,
}

/// What happened in a step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Events {
    pub jumped: bool,
    pub landed: bool,
    /// The character pushes against the left (-1) or right (1) end of the level.
    pub edge: i8,
}

#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub x: f32,
    /// The feet.
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    /// Standing on a floor.
    pub grounded: bool,
    /// 1 facing right, -1 left.
    pub facing: f32,
    /// Tiles walked (for the run animation).
    pub walked: f32,
    coyote: f32,
    buffer: f32,
    drop: f32,
}

impl Default for Body {
    fn default() -> Self {
        Body::at(super::level::WAY_UP_X + 2.0, GROUND)
    }
}

impl Body {
    pub fn at(x: f32, y: f32) -> Self {
        Body { x, y, vx: 0.0, vy: 0.0, grounded: true, facing: 1.0, walked: 0.0, coyote: 0.0, buffer: 0.0, drop: 0.0 }
    }

    /// The speed a jump starts with.
    fn jump_speed() -> f32 {
        (2.0 * GRAVITY * JUMP_HEIGHT).sqrt()
    }

    /// Whether the character stands still on a floor.
    pub fn resting(&self) -> bool {
        self.grounded && self.vx == 0.0 && self.vy == 0.0
    }

    /// Moves the character for `dt` seconds in `level`.
    pub fn step(&mut self, level: &Level, input: Input, dt: f32) -> Events {
        let mut ev = Events::default();
        // Sideways: the speed follows the keys, quicker on the floor.
        let top = if input.run { RUN } else { WALK };
        let want = input.dir.clamp(-1.0, 1.0) * top;
        let accel = if self.grounded { ACCEL_GROUND } else { ACCEL_AIR } * dt;
        self.vx += (want - self.vx).clamp(-accel, accel);
        if input.dir != 0.0 {
            self.facing = input.dir.signum();
        }
        let x0 = self.x;
        self.x += self.vx * dt;
        let (lo, hi) = (HALF_W, level.width - HALF_W);
        if self.x < lo {
            self.x = lo;
            self.vx = 0.0;
            ev.edge = if input.dir < 0.0 { -1 } else { 0 };
        } else if self.x > hi {
            self.x = hi;
            self.vx = 0.0;
            ev.edge = if input.dir > 0.0 { 1 } else { 0 };
        }
        if self.grounded {
            self.walked += (self.x - x0).abs();
        }
        // Walking off a ledge.
        if self.grounded && self.y < GROUND && level.ledge_at(self.x, self.y).is_none() {
            self.grounded = false;
            self.coyote = COYOTE;
        }
        if input.drop && self.grounded && self.y < GROUND {
            self.grounded = false;
            self.coyote = 0.0;
            self.drop = DROP;
        }
        // Jumping: buffered presses, coyote time, a lower jump when let go early.
        self.buffer = if input.jump_pressed { BUFFER } else { (self.buffer - dt).max(0.0) };
        self.coyote = if self.grounded { COYOTE } else { (self.coyote - dt).max(0.0) };
        self.drop = (self.drop - dt).max(0.0);
        if self.buffer > 0.0 && self.coyote > 0.0 {
            self.vy = -Self::jump_speed();
            (self.grounded, self.buffer, self.coyote) = (false, 0.0, 0.0);
            ev.jumped = true;
        }
        if !input.jump_held && self.vy < 0.0 {
            self.vy *= CUT.powf(dt * 30.0).max(CUT);
        }
        if !self.grounded {
            self.vy = (self.vy + GRAVITY * dt).min(FALL_MAX);
            let to = self.y + self.vy * dt;
            match level.landing(self.x, self.y, to, self.vy < 0.0 || self.drop > 0.0) {
                Some(floor) if self.vy >= 0.0 => {
                    (self.y, self.vy, self.grounded) = (floor, 0.0, true);
                    ev.landed = true;
                }
                _ => self.y = to,
            }
        } else {
            self.vy = 0.0;
        }
        if self.vx.abs() < 0.01 && input.dir == 0.0 {
            self.vx = 0.0;
        }
        ev
    }

    /// Puts the character down standing at `(x, y)`.
    pub fn place(&mut self, x: f32, y: f32) {
        (self.x, self.y, self.vx, self.vy, self.grounded) = (x, y, 0.0, 0.0, true);
        (self.coyote, self.buffer, self.drop) = (0.0, 0.0, 0.0);
    }
}
