//! The check of a generated level, a pure function over it: every platform can be reached from the ground by jumping
//! alone (each jump is played with the character's own rules), the tunnels are entered by dropping and left by
//! jumping, every lift goes to its top and back, every spring throws onto its platform, every item has a floor under
//! it, and a route leads to it that arrives when it is run. Debug builds run it on every level they build and report
//! what fails.

use super::body::{Body, Facing, Input, JUMP_HEIGHT, Pace};
use super::level::{Level, Platform, SHAFT_W, START, STRETCH_W};
use super::route::{Guidance, QUICK, Route, Trip};
use super::section::{Climb, Lift, Spring};
use super::spot::Spot;
use filemar_fs::listing::ItemIx;

/// Seconds per simulated step, and how many steps a jump or a drop takes at most.
const DT: f32 = 1.0 / 60.0;
const STEPS: usize = 120;
/// How many steps a ride through a whole level takes at most.
const RIDE_STEPS: usize = 240;
/// How far inside a platform's end a jump starts, how far sideways one goes at most, and how near its goal the
/// character stops steering (tiles).
const INSET: f32 = 0.3;
const SIDEWAYS: f32 = 3.0;
const NEAR: f32 = 0.2;

/// What the check found wrong.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Problem {
    /// No jump leads to the platform that starts here.
    PlatformOutOfReach(Spot),
    /// Who drops through the floor here does not land on the next one below, or does not get back up.
    TunnelCutOff(Spot),
    /// The lift whose shaft starts here does not go to its top, or not back down.
    LiftStuck(Spot),
    /// The spring here does not throw onto its platform.
    SpringMisses(Spot),
    /// The item stands on nothing.
    ItemInAir(ItemIx),
    /// No route leads to the item from the ground or a tunnel.
    NoRoute(ItemIx),
    /// The route to the item does not arrive from here.
    RouteFails(ItemIx, Spot),
}

/// Checks `level`; an empty result means everything can be reached.
pub(crate) fn check(level: &Level) -> Vec<Problem> {
    let mut problems = Vec::new();
    let (mut reached, mut open): (Vec<&Platform>, Vec<&Platform>) = level.platforms.iter().partition(|p| !p.floats());
    loop {
        let jumps_to = |p: &Platform| {
            let ground = Spot::on_ground(f32::midpoint(p.span.x0, p.span.x1));
            jump_lands(level, ground, p) || reached.iter().any(|from| jump_lands(level, takeoff(from, p), p))
        };
        let (new, rest): (Vec<&Platform>, Vec<&Platform>) = open.iter().partition(|p| jumps_to(p));
        open = rest;
        if new.is_empty() {
            break;
        }
        reached.extend(new);
    }
    problems.extend(open.iter().map(|p| Problem::PlatformOutOfReach(Spot { x: p.span.x0, y: p.y })));
    // Beside the first shaft: in a shaft one would ride instead of dropping.
    let x = START + SHAFT_W + STRETCH_W / 2.0;
    for (upper, lower) in level.long_floors().zip(level.long_floors().skip(1)) {
        let (upper, lower) = (Spot { x, y: upper }, Spot { x, y: lower });
        let down = play(level, upper, x, Input { drop: true, ..Input::default() });
        let up = play(level, lower, x, JUMP);
        if down != Some(lower) || up != Some(upper) {
            problems.push(Problem::TunnelCutOff(upper));
        }
    }
    for section in &level.sections {
        if let Some(lift) = section.lift.as_ref().filter(|l| !lift_goes(level, l)) {
            problems.push(Problem::LiftStuck(Spot { x: lift.shaft.x0, y: lift.bottom() }));
        }
        if let Some(spring) = section.spring.filter(|s| !spring_throws(level, s)) {
            problems.push(Problem::SpringMisses(spring.spot));
        }
    }
    problems.extend(level.targets().filter(|t| !level.carries(t.spot)).map(|t| Problem::ItemInAir(t.item)));
    // To each item from the ground, and from the item before it as with Ctrl+→.
    let mut before: Option<Spot> = None;
    for t in level.targets() {
        let ground = Spot::on_ground(t.spot.x);
        if Route::find(level, ground, t.spot, f32::INFINITY).is_none() {
            problems.push(Problem::NoRoute(t.item));
        }
        for from in before.replace(t.spot).into_iter().chain([ground]) {
            if Route::find(level, from, t.spot, QUICK).is_some() && !arrives(level, from, t.spot) {
                problems.push(Problem::RouteFails(t.item, from));
            }
        }
    }
    problems
}

/// A full jump.
const JUMP: Input = Input {
    dir: None,
    run: false,
    jump_held: true,
    jump_pressed: true,
    drop: false,
    climb: None,
    up_pressed: false,
    pace: Pace::Moving,
};

/// Whether a trip from `from` ends at `to`.
fn arrives(level: &Level, from: Spot, to: Spot) -> bool {
    let (mut body, mut trip) = (Body::at(from), Trip::new(to, QUICK));
    loop {
        match trip.guide(level, &body, Pace::Moving, DT) {
            Guidance::Go(input) => _ = body.step(level, input, DT),
            Guidance::There => return true,
            Guidance::Off => return false,
        }
    }
}

/// Whether `lift` takes the character from its lowest stop to its top and back while the key is held.
fn lift_goes(level: &Level, lift: &Lift) -> bool {
    let mut body = Body::at(Spot { x: f32::midpoint(lift.shaft.x0, lift.shaft.x1), y: lift.bottom() });
    [(Climb::Up, lift.top()), (Climb::Down, lift.bottom())].into_iter().all(|(climb, end)| {
        let input = Input { climb: Some(climb), ..Input::default() };
        (0..RIDE_STEPS).any(|_| {
            body.step(level, input, DT);
            body.grounded() && body.y() == end
        })
    })
}

/// Whether `spring` throws the character onto its platform.
fn spring_throws(level: &Level, spring: &Spring) -> bool {
    let up = Input { up_pressed: true, climb: Some(Climb::Up), ..Input::default() };
    play(level, spring.spot, spring.spot.x, up).is_some_and(|end| end.y == spring.top)
}

/// Where on `from` a jump to `to` starts: as near to its middle as `from` goes.
fn takeoff(from: &Platform, to: &Platform) -> Spot {
    let middle = f32::midpoint(to.span.x0, to.span.x1);
    Spot { x: middle.clamp(from.span.x0 + INSET, from.span.x1 - INSET), y: from.y }
}

/// Whether a jump from `from` towards the middle of `to` lands on it.
fn jump_lands(level: &Level, from: Spot, to: &Platform) -> bool {
    let middle = f32::midpoint(to.span.x0, to.span.x1);
    let rise = from.y - to.y;
    let in_range = rise > 0.0 && rise < JUMP_HEIGHT && (from.x - middle).abs() < SIDEWAYS;
    in_range && play(level, from, middle, JUMP).is_some_and(|end| end.y == to.y)
}

/// Where the character lands that starts at `from` with `input` and steers to `x` in the air.
fn play(level: &Level, from: Spot, x: f32, input: Input) -> Option<Spot> {
    let mut body = Body::at(from);
    let mut input = input;
    for _ in 0..STEPS {
        let dx = x - body.x();
        input.dir = (dx.abs() > NEAR).then(|| Facing::of(dx));
        body.step(level, input, DT);
        (input.jump_pressed, input.drop, input.up_pressed) = (false, false, false);
        if body.grounded() {
            return Some(body.spot());
        }
    }
    None
}
