//! The character's movement over the level's flat ground, forgiving like the good platformers: a jump pressed a
//! moment before landing still comes (jump buffering), letting go early makes it lower, only the level's ends stop
//! the character, and nothing hurts. Units are tiles and seconds, `y` grows downwards (the feet's height).

use super::level::{GROUND, Level};

/// Walking and running speed, and how fast the speed follows the keys on the ground and in the air.
pub(crate) const WALK: f32 = 7.0;
pub(crate) const RUN: f32 = 11.5;
const ACCEL_GROUND: f32 = 70.0;
const ACCEL_AIR: f32 = 45.0;
/// Gravity, the highest jump (tiles), the fastest fall, and the speed kept when the jump key is let go while
/// rising.
const GRAVITY: f32 = 62.0;
pub(crate) const JUMP_HEIGHT: f32 = 4.3;
const FALL_MAX: f32 = 26.0;
const CUT: f32 = 0.45;
/// How long a jump press waits for the ground.
const BUFFER: f32 = 0.13;
/// Half the character's width: how close it comes to the level's ends.
pub(crate) const HALF_W: f32 = 0.4;

/// A way along the level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Facing {
    Left,
    Right,
}

impl Facing {
    /// The sign of a move this way along `x`: -1 or 1.
    pub(crate) fn sign(self) -> f32 {
        match self {
            Facing::Left => -1.0,
            Facing::Right => 1.0,
        }
    }

    /// The way of a move by `dx` along `x` (a move by 0 counts as to the right).
    pub(crate) fn of(dx: f32) -> Facing {
        if dx < 0.0 { Facing::Left } else { Facing::Right }
    }
}

/// What the keys (or the auto-walk) ask for this step.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Input {
    /// The way to walk (`None`: stand).
    pub dir: Option<Facing>,
    pub run: bool,
    pub jump_held: bool,
    /// The jump key went down since the last step.
    pub jump_pressed: bool,
}

/// Where the feet were when a jump started.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Takeoff {
    pub x: f32,
    pub y: f32,
}

/// What happened in a step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Events {
    pub jumped: bool,
    pub landed: bool,
    /// The character pushes against this end of the level.
    pub edge: Option<Facing>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Body {
    x: f32,
    /// The feet.
    y: f32,
    vx: f32,
    vy: f32,
    /// Standing on the ground.
    grounded: bool,
    facing: Facing,
    /// Tiles walked (for the run animation).
    walked: f32,
    /// Where the jump in progress started (`None`: not jumping).
    takeoff: Option<Takeoff>,
    buffer: f32,
}

impl Default for Body {
    fn default() -> Self {
        Body::at(super::level::WAY_UP_X + 2.0)
    }
}

impl Body {
    pub(crate) fn x(&self) -> f32 {
        self.x
    }

    pub(crate) fn y(&self) -> f32 {
        self.y
    }

    pub(crate) fn vx(&self) -> f32 {
        self.vx
    }

    pub(crate) fn vy(&self) -> f32 {
        self.vy
    }

    pub(crate) fn grounded(&self) -> bool {
        self.grounded
    }

    pub(crate) fn facing(&self) -> Facing {
        self.facing
    }

    pub(crate) fn walked(&self) -> f32 {
        self.walked
    }

    /// Where the jump in progress started (`None`: not jumping).
    pub(crate) fn takeoff(&self) -> Option<Takeoff> {
        self.takeoff
    }

    /// The character standing on the ground at `x`.
    pub(crate) fn at(x: f32) -> Self {
        Body {
            x,
            y: GROUND,
            vx: 0.0,
            vy: 0.0,
            grounded: true,
            facing: Facing::Right,
            walked: 0.0,
            takeoff: None,
            buffer: 0.0,
        }
    }

    /// The speed a jump starts with.
    fn jump_speed() -> f32 {
        (2.0 * GRAVITY * JUMP_HEIGHT).sqrt()
    }

    /// Whether the character stands still on the ground.
    pub(crate) fn resting(&self) -> bool {
        self.grounded && self.vx == 0.0 && self.vy == 0.0
    }

    /// Moves the character for `dt` seconds in `level`.
    pub(crate) fn step(&mut self, level: &Level, input: Input, dt: f32) -> Events {
        let mut ev = Events::default();
        // Sideways: the speed follows the keys, quicker on the floor.
        let top = if input.run { RUN } else { WALK };
        let want = input.dir.map_or(0.0, Facing::sign) * top;
        let accel = if self.grounded { ACCEL_GROUND } else { ACCEL_AIR } * dt;
        self.vx += (want - self.vx).clamp(-accel, accel);
        if let Some(dir) = input.dir {
            self.facing = dir;
        }
        let x0 = self.x;
        self.x += self.vx * dt;
        let (lo, hi) = (HALF_W, level.width - HALF_W);
        if self.x < lo {
            self.x = lo;
            self.vx = 0.0;
            ev.edge = input.dir.filter(|&d| d == Facing::Left);
        } else if self.x > hi {
            self.x = hi;
            self.vx = 0.0;
            ev.edge = input.dir.filter(|&d| d == Facing::Right);
        }
        if self.grounded {
            self.walked += (self.x - x0).abs();
        }
        // Jumping: buffered presses, a lower jump when let go early.
        self.buffer = if input.jump_pressed { BUFFER } else { (self.buffer - dt).max(0.0) };
        if self.buffer > 0.0 && self.grounded {
            self.vy = -Self::jump_speed();
            (self.grounded, self.buffer) = (false, 0.0);
            self.takeoff = Some(Takeoff { x: self.x, y: self.y });
            ev.jumped = true;
        }
        if !input.jump_held && self.vy < 0.0 {
            self.vy *= CUT.powf(dt * 30.0).max(CUT);
        }
        if !self.grounded {
            // The mean of the speed before and after the step: a jump rises as high at any frame rate (with the
            // speed after it alone, long frames of a slow machine cut every jump short of the bells).
            let v0 = self.vy;
            self.vy = (v0 + GRAVITY * dt).min(FALL_MAX);
            let to = self.y + f32::midpoint(v0, self.vy) * dt;
            if self.vy >= 0.0 && to >= GROUND {
                (self.y, self.vy, self.grounded, self.takeoff) = (GROUND, 0.0, true, None);
                ev.landed = true;
            } else {
                self.y = to;
            }
        }
        if self.vx.abs() < 0.01 && input.dir.is_none() {
            self.vx = 0.0;
        }
        ev
    }

    /// Stops the horizontal motion.
    pub(crate) fn halt(&mut self) {
        self.vx = 0.0;
    }

    /// Moves the character sideways to `x` (in the air: it keeps falling from there).
    pub(crate) fn set_x(&mut self, x: f32) {
        self.x = x;
    }

    /// Puts the character down standing on the ground of `level` at `x` (inside the level).
    pub(crate) fn place_on(&mut self, level: &Level, x: f32) {
        let (facing, walked) = (self.facing, self.walked);
        *self = Body { facing, walked, ..Body::at(x.clamp(HALF_W, (level.width - HALF_W).max(HALF_W))) };
    }
}
