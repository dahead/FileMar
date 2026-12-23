//! The character's movement over the level's floors, forgiving like the good platformers: a jump pressed a moment
//! before landing or a moment after running off an edge still comes, letting go early makes it lower, floors are
//! passed from below and dropped through on purpose, only the level's ends stop the character, and nothing hurts. Units are tiles and seconds, `y` grows downwards (the feet's height).

use super::level::{Level, WAY_UP};
use super::spot::Spot;

/// Walking and running speed, and how fast the speed follows the keys on the ground and in the air.
const WALK: f32 = 7.0;
const RUN: f32 = 11.5;
const ACCEL_GROUND: f32 = 70.0;
const ACCEL_AIR: f32 = 45.0;
/// Gravity, the highest jump (tiles), the fastest fall, and the speed kept when the jump key is let go while
/// rising.
const GRAVITY: f32 = 62.0;
pub(super) const JUMP_HEIGHT: f32 = 4.3;
const FALL_MAX: f32 = 26.0;
const CUT: f32 = 0.45;
/// How long a jump press waits for the ground.
const BUFFER: f32 = 0.13;
/// How long after running off an edge a jump still counts.
const GRACE: f32 = 0.08;
/// How far a drop starts below the floor it goes through (tiles).
const THROUGH: f32 = 0.02;
/// Half the character's width: how close it comes to the level's ends.
const HALF_W: f32 = 0.4;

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
    /// Drop through the floor to the one below.
    pub drop: bool,
}

/// What carries the character.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Support {
    /// It stands on a floor.
    Floor,
    /// It jumps or falls; a jump still counts for `grace` seconds (after running off an edge).
    Air { grace: f32 },
}

/// What happened in a step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Events {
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
    support: Support,
    facing: Facing,
    /// Tiles walked (for the run animation).
    walked: f32,
    buffer: f32,
}

impl Default for Body {
    fn default() -> Self {
        Body::at(WAY_UP.beside(2.0))
    }
}

impl Body {
    /// Where the feet are, standing or in the air.
    pub(crate) fn spot(&self) -> Spot {
        Spot { x: self.x, y: self.y }
    }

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
        self.support == Support::Floor
    }

    pub(crate) fn facing(&self) -> Facing {
        self.facing
    }

    pub(crate) fn walked(&self) -> f32 {
        self.walked
    }

    /// The character standing at `spot`.
    pub(crate) fn at(spot: Spot) -> Self {
        Body {
            x: spot.x,
            y: spot.y,
            vx: 0.0,
            vy: 0.0,
            support: Support::Floor,
            facing: Facing::Right,
            walked: 0.0,
            buffer: 0.0,
        }
    }

    /// The speed a jump starts with.
    fn jump_speed() -> f32 {
        (2.0 * GRAVITY * JUMP_HEIGHT).sqrt()
    }

    /// Whether the character stands still on a floor.
    pub(crate) fn resting(&self) -> bool {
        self.grounded() && self.vx == 0.0 && self.vy == 0.0
    }

    /// Moves the character for `dt` seconds in `level`.
    pub(crate) fn step(&mut self, level: &Level, input: Input, dt: f32) -> Events {
        let mut ev = Events::default();
        // Sideways: the speed follows the keys, quicker on the floor.
        let top = if input.run { RUN } else { WALK };
        let want = input.dir.map_or(0.0, Facing::sign) * top;
        let accel = if self.grounded() { ACCEL_GROUND } else { ACCEL_AIR } * dt;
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
        if self.grounded() {
            self.walked += (self.x - x0).abs();
        }
        match self.support {
            Support::Floor if input.drop && self.y < level.lowest_floor() => {
                self.y += THROUGH;
                self.support = Support::Air { grace: 0.0 };
            }
            Support::Floor if !level.carries(self.spot()) => self.support = Support::Air { grace: GRACE },
            Support::Floor => {}
            Support::Air { grace } => self.support = Support::Air { grace: (grace - dt).max(0.0) },
        }
        // Jumping: buffered presses, a lower jump when let go early.
        self.buffer = if input.jump_pressed { BUFFER } else { (self.buffer - dt).max(0.0) };
        let can_jump = match self.support {
            Support::Floor => true,
            Support::Air { grace } => grace > 0.0,
        };
        if self.buffer > 0.0 && can_jump {
            self.vy = -Self::jump_speed();
            self.buffer = 0.0;
            self.support = Support::Air { grace: 0.0 };
        }
        if !input.jump_held && self.vy < 0.0 {
            self.vy *= CUT.powf(dt * 30.0).max(CUT);
        }
        if !self.grounded() {
            // The mean of the speed before and after the step: a jump rises as high at any frame rate (with the
            // speed after it alone, long frames of a slow machine cut every jump short of the next storey).
            let v0 = self.vy;
            self.vy = (v0 + GRAVITY * dt).min(FALL_MAX);
            let to = self.y + f32::midpoint(v0, self.vy) * dt;
            // Only who falls lands: floors are open from below.
            match level.landing(self.x, self.y, to) {
                Some(floor) => (self.y, self.vy, self.support) = (floor, 0.0, Support::Floor),
                None => self.y = to,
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

    /// Moves the character along when what it stands at moved from `from` to `to`.
    pub(crate) fn carry(&mut self, from: Spot, to: Spot) {
        self.x += to.x - from.x;
        self.y += to.y - from.y;
    }

    /// Fits the character into `level` after it was laid out anew: inside its ends, not under its lowest floor, and
    /// falling where the floor it stood on is gone.
    pub(crate) fn settle(&mut self, level: &Level) {
        self.x = Self::inside(level, self.x);
        self.y = self.y.min(level.lowest_floor());
        if self.grounded() && !level.carries(self.spot()) {
            self.support = Support::Air { grace: 0.0 };
        }
    }

    /// Puts the character down on the floor at or under `spot` (moved inside `level`).
    pub(crate) fn place_on(&mut self, level: &Level, spot: Spot) {
        let (facing, walked) = (self.facing, self.walked);
        let spot = level.floor_under(Spot { x: Self::inside(level, spot.x), ..spot });
        *self = Body { facing, walked, ..Body::at(spot) };
    }

    /// `x` moved inside the ends of `level`.
    fn inside(level: &Level, x: f32) -> f32 {
        x.clamp(HALF_W, (level.width - HALF_W).max(HALF_W))
    }
}
