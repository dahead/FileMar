//! The check of a generated level, a pure function over it: every platform can be reached from the ground by jumping
//! alone (each jump is played with the character's own rules), the tunnels are entered by dropping and left by
//! jumping, and every item has a floor under it. Debug builds run it on every level they build and report what fails.

use super::body::{Body, Facing, Input, JUMP_HEIGHT};
use super::level::{Level, Platform};
use super::spot::Spot;
use filemar_fs::listing::ItemIx;

/// Seconds per simulated step, and how many steps a jump or a drop takes at most.
const DT: f32 = 1.0 / 60.0;
const STEPS: usize = 120;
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
    /// The item stands on nothing.
    ItemInAir(ItemIx),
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
    let x = level.width / 2.0;
    for (upper, lower) in level.long_floors().zip(level.long_floors().skip(1)) {
        let (upper, lower) = (Spot { x, y: upper }, Spot { x, y: lower });
        let down = play(level, upper, x, Input { drop: true, ..Input::default() });
        let up = play(level, lower, x, JUMP);
        if down != Some(lower) || up != Some(upper) {
            problems.push(Problem::TunnelCutOff(upper));
        }
    }
    problems.extend(level.targets().filter(|t| !level.carries(t.spot)).map(|t| Problem::ItemInAir(t.item)));
    problems
}

/// A full jump.
const JUMP: Input = Input { dir: None, run: false, jump_held: true, jump_pressed: true, drop: false };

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
        (input.jump_pressed, input.drop) = (false, false);
        if body.grounded() {
            return Some(body.spot());
        }
    }
    None
}
