//! The character's movement over the level's floors, forgiving like the good platformers: a jump pressed a moment
//! before landing or a moment after running off an edge still comes, letting go early makes it lower, floors are
//! passed from below and dropped through on purpose, only the level's ends stop the character, and nothing hurts. In a
//! shaft the lift takes the character up and down for as long as the key is held and then on to the next stop; a spring
//! throws who jumps onto it (or asks for it) up to the top storey. Units are tiles and seconds, `y` grows downwards
//! (the feet's height).

use super::level::{Level, WAY_UP};
use super::section::{Climb, Lift, Spring};
use super::spot::Spot;

/// Walking and running speed, and how fast the speed follows the keys on the ground and in the air.
const WALK: f32 = 7.0;
pub(super) const RUN: f32 = 11.5;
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
/// Half the character's width: how close it comes to the level's ends and to the walls of a lift.
const HALF_W: f32 = 0.4;
/// How fast a lift goes: from the ground to the top of a level in about 1.5 seconds.
pub(super) const LIFT_SPEED: f32 = 8.5;
/// How far above its goal a spring throws the character (tiles).
const OVERSHOOT: f32 = 0.7;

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

    /// The other way.
    pub(crate) fn turned(self) -> Facing {
        match self {
            Facing::Left => Facing::Right,
            Facing::Right => Facing::Left,
        }
    }

    /// The way of a move by `dx` along `x` (a move by 0 counts as to the right).
    pub(crate) fn of(dx: f32) -> Facing {
        if dx < 0.0 { Facing::Left } else { Facing::Right }
    }
}

/// Whether lifts and springs take their time (else, with reduced motion, the character is there at once).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Pace {
    #[default]
    Moving,
    AtOnce,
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
    /// Drop through the floor to the one below (the key went down since the last step).
    pub drop: bool,
    /// The way up or down the lift is asked for, for as long as the key is held.
    pub climb: Option<Climb>,
    /// The key up went down since the last step.
    pub up_pressed: bool,
    pub pace: Pace,
}

/// What carries the character.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Support {
    /// It stands on a floor, or in a lift that waits at a stop.
    Floor,
    /// It rides a lift to the stop at height `to`.
    Lift { to: f32, climb: Climb },
    /// It is in the air.
    Air(Flight),
}

/// How the character came into the air.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Flight {
    /// It fell; a jump still counts for `grace` seconds (after running off an edge).
    Fall { grace: f32 },
    /// It jumped.
    Jump,
    /// A spring threw it: straight up, however the keys are held, until it lands.
    Launch,
}

/// The character came down on a floor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Touchdown {
    pub at: Spot,
    /// How fast it fell (tiles per second).
    pub speed: f32,
}

/// What happened in a step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Events {
    /// The character pushes against this end of the level.
    pub edge: Option<Facing>,
    /// It came down on a floor and stays there (a spring throws it on at once).
    pub landed: Option<Touchdown>,
}

/// Where a lift's cabin belongs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Cabin {
    /// The character is in it: it is exactly at this height.
    Aboard(f32),
    /// It waits at this height, or is on its way there.
    Waiting(f32),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Body {
    x: f32,
    /// The feet.
    y: f32,
    vx: f32,
    vy: f32,
    support: Support,
    /// The height of the floor it stands on or stood on last: the lifts' cabins wait there.
    stood: f32,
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

    /// Whether it jumps, falls or is thrown.
    pub(crate) fn airborne(&self) -> bool {
        matches!(self.support, Support::Air(_))
    }

    /// Whether a spring has thrown it and it has not landed yet.
    pub(crate) fn launched(&self) -> bool {
        self.support == Support::Air(Flight::Launch)
    }

    /// The height its lift's cabin is at right now, while it stands in one or rides it.
    fn aboard(&self, lift: &Lift) -> Option<f32> {
        (lift.shaft.contains(self.x) && !self.airborne()).then_some(self.y)
    }

    /// The height at which the cabin of `lift` belongs: under the character's feet, else at the stop nearest to the
    /// floor it stood on last.
    pub(crate) fn cabin(&self, lift: &Lift) -> Cabin {
        match self.aboard(lift) {
            Some(y) => Cabin::Aboard(y),
            None => Cabin::Waiting(lift.waiting(self.stood)),
        }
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
            stood: spot.y,
            facing: Facing::Right,
            walked: 0.0,
            buffer: 0.0,
        }
    }

    /// The speed upwards that rises `height` tiles.
    fn speed_to_rise(height: f32) -> f32 {
        (2.0 * GRAVITY * height).sqrt()
    }

    /// How long a jump `height` tiles high is in the air until it lands `rise` tiles above its start (seconds).
    pub(super) fn air_time(height: f32, rise: f32) -> f32 {
        Self::speed_to_rise(height) / GRAVITY + (2.0 * (height - rise).max(0.0) / GRAVITY).sqrt()
    }

    /// How long a spring's throw onto a platform `rise` tiles above it takes (seconds).
    pub(super) fn launch_time(rise: f32) -> f32 {
        Self::air_time(rise + OVERSHOOT, rise)
    }

    /// How far it still goes when it stops walking (tiles).
    pub(super) fn braking_distance(&self) -> f32 {
        let slowing = if self.grounded() { ACCEL_GROUND } else { ACCEL_AIR };
        self.vx * self.vx / (2.0 * slowing)
    }

    /// Whether the character stands still on a floor.
    pub(crate) fn resting(&self) -> bool {
        self.grounded() && self.vx == 0.0 && self.vy == 0.0
    }

    /// Moves the character for `dt` seconds in `level`.
    pub(crate) fn step(&mut self, level: &Level, input: Input, dt: f32) -> Events {
        let mut ev = Events::default();
        if self.grounded() {
            if let Some(spring) = level.spring_at(self.spot()).filter(|_| input.up_pressed) {
                self.launch(spring, input.pace);
            } else if let Some(lift) = level.lift_at(self.x) {
                self.board(lift, input);
            }
        }
        if let Support::Lift { to, climb } = self.support {
            match level.lift_at(self.x) {
                Some(lift) => self.ride(lift, (to, climb), input, dt),
                None => self.support = Support::Air(Flight::Fall { grace: 0.0 }),
            }
            self.stood = self.y;
            return ev;
        }
        // Sideways: the speed follows the keys, quicker on the floor.
        let dir = input.dir.filter(|_| !self.launched());
        let top = if input.run { RUN } else { WALK };
        let want = dir.map_or(0.0, Facing::sign) * top;
        let accel = if self.grounded() { ACCEL_GROUND } else { ACCEL_AIR } * dt;
        self.vx += (want - self.vx).clamp(-accel, accel);
        if let Some(dir) = dir {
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
            // In a shaft the cabin's floor stays closed: there the key takes the lift.
            Support::Floor if input.drop && self.y < level.lowest_floor() && level.lift_at(self.x).is_none() => {
                self.y += THROUGH;
                self.support = Support::Air(Flight::Fall { grace: 0.0 });
            }
            Support::Floor if !level.carries(self.spot()) => match level.step_from(self.spot()) {
                Some(floor) => self.y = floor,
                None => self.support = Support::Air(Flight::Fall { grace: GRACE }),
            },
            Support::Air(Flight::Fall { grace }) => {
                self.support = Support::Air(Flight::Fall { grace: (grace - dt).max(0.0) });
            }
            Support::Floor | Support::Lift { .. } | Support::Air(Flight::Jump | Flight::Launch) => {}
        }
        // Jumping: buffered presses, a lower jump when let go early.
        self.buffer = if input.jump_pressed { BUFFER } else { (self.buffer - dt).max(0.0) };
        let can_jump = match self.support {
            Support::Floor => true,
            Support::Air(Flight::Fall { grace }) => grace > 0.0,
            Support::Lift { .. } | Support::Air(Flight::Jump | Flight::Launch) => false,
        };
        if self.buffer > 0.0 && can_jump {
            self.vy = -Self::speed_to_rise(JUMP_HEIGHT);
            self.buffer = 0.0;
            self.support = Support::Air(Flight::Jump);
        }
        if !input.jump_held && self.vy < 0.0 && !self.launched() {
            self.vy *= CUT.powf(dt * 30.0).max(CUT);
        }
        if !self.grounded() {
            // The mean of the speed before and after the step: a jump rises as high at any frame rate (with the
            // speed after it alone, long frames of a slow machine cut every jump short of the next storey).
            let v0 = self.vy;
            self.vy = (v0 + GRAVITY * dt).min(FALL_MAX);
            let to = self.y + f32::midpoint(v0, self.vy) * dt;
            // Only who falls lands: floors are open from below.
            match level.landing(self.x, self.y, to, self.stood) {
                Some(floor) => {
                    let jumped = self.support == Support::Air(Flight::Jump);
                    let speed = self.vy;
                    (self.y, self.vy, self.support) = (floor, 0.0, Support::Floor);
                    if let Some(spring) = level.spring_at(self.spot()).filter(|_| jumped) {
                        self.launch(spring, input.pace);
                    } else {
                        ev.landed = Some(Touchdown { at: self.spot(), speed });
                    }
                }
                None => self.y = to,
            }
        }
        if self.grounded() {
            self.stood = self.y;
        }
        if self.vx.abs() < 0.01 && input.dir.is_none() {
            self.vx = 0.0;
        }
        ev
    }

    /// Sets `lift`, in whose shaft the character stands, going if `input` asks for it: a press at once, a key held
    /// once the character no longer walks (so it can get off with the key still down). With reduced motion each press
    /// is one stop.
    fn board(&mut self, lift: &Lift, input: Input) {
        let pressed = match input.climb {
            Some(Climb::Up) => input.up_pressed,
            Some(Climb::Down) => input.drop,
            None => false,
        };
        let held = input.dir.is_none() && input.pace == Pace::Moving;
        if let Some(climb) = input.climb.filter(|_| pressed || held)
            && let Some(to) = lift.next_stop(self.y, climb)
        {
            self.support = Support::Lift { to, climb };
        }
    }

    /// Rides `lift` for `dt` seconds to its stop at `to`, and on past it while the key is held.
    fn ride(&mut self, lift: &Lift, (mut to, mut climb): (f32, Climb), input: Input, dt: f32) {
        (self.vx, self.vy) = (0.0, 0.0);
        // Who got on at the edge is drawn all the way in.
        let inside = self.x.clamp(lift.shaft.x0 + HALF_W, lift.shaft.x1 - HALF_W);
        self.x += (inside - self.x).clamp(-WALK * dt, WALK * dt);
        // Turned around on the way.
        if let Some(turned) = input.climb.filter(|&c| c != climb)
            && let Some(back) = lift.next_stop(self.y, turned)
        {
            (to, climb) = (back, turned);
        }
        let mut left = match input.pace {
            Pace::Moving => LIFT_SPEED * dt,
            Pace::AtOnce => (to - self.y).abs(),
        };
        loop {
            let way = to - self.y;
            if way.abs() > left {
                self.y += left.copysign(way);
                self.support = Support::Lift { to, climb };
                return;
            }
            left -= way.abs();
            self.y = to;
            let goes_on = input.climb == Some(climb) && input.dir.is_none() && input.pace == Pace::Moving;
            match lift.next_stop(to, climb).filter(|_| goes_on) {
                Some(next) => to = next,
                None => {
                    self.support = Support::Floor;
                    return;
                }
            }
        }
    }

    /// Lets `spring` throw the character up onto its platform.
    fn launch(&mut self, spring: Spring, pace: Pace) {
        self.vx = 0.0;
        self.buffer = 0.0;
        match pace {
            Pace::Moving => {
                self.vy = -Self::speed_to_rise(self.y - spring.top + OVERSHOOT);
                self.support = Support::Air(Flight::Launch);
            }
            Pace::AtOnce => (self.y, self.vy, self.support) = (spring.top, 0.0, Support::Floor),
        }
    }

    /// Turns the character without a step.
    pub(super) fn face(&mut self, facing: Facing) {
        self.facing = facing;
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
    /// falling where the floor it stood on is gone. In a shaft it stands in the cabin at the nearest stop.
    pub(crate) fn settle(&mut self, level: &Level) {
        self.x = Self::inside(level, self.x);
        self.y = self.y.min(level.lowest_floor());
        if self.airborne() {
            return;
        }
        if let Some(lift) = level.lift_at(self.x) {
            (self.y, self.support) = (lift.waiting(self.y), Support::Floor);
        } else if !level.carries(self.spot()) {
            self.support = Support::Air(Flight::Fall { grace: 0.0 });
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
