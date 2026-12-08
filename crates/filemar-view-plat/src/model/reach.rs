//! The reachability check of a generated level, a pure function over it: no two neighboring floors differ by more
//! than a step, a step is lower than the highest jump, the character gets from one end to the other and back by
//! walking, running and hopping the way a player and click-to-move do (jumping where higher terrain blocks it)
//! without ringing a single bell on the way, and a jump straight up from each file's pedestal rings its bell.
//! Debug builds run it on every level they build and report what fails.

use super::bell;
use super::body::{Body, Facing, Input, JUMP_HEIGHT};
use super::level::{Level, ObjectIx};
use super::terrain::{EPS, MAX_RISE};

/// Seconds per simulated step, and the most simulated time per tile of the level.
const DT: f32 = 1.0 / 60.0;
const SECONDS_PER_TILE: f32 = 0.6;

/// What the check found wrong.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Problem {
    /// Two neighboring floors meet at `x` with `rise` tiles between them.
    Step { x: f32, rise: f32 },
    /// The highest jump does not clear a step.
    JumpTooLow,
    /// Moving toward `dir` (in the given style) the character got stuck at `x`.
    Stuck { x: f32, dir: Facing, style: Style },
    /// Crossing the level rang the bell of object `object` at `x`.
    Rung { x: f32, object: ObjectIx, dir: Facing, style: Style },
    /// A jump straight up from object `object`'s pedestal does not ring its bell.
    BellOutOfReach { object: ObjectIx },
}

/// How a traversal moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Style {
    /// Jumps only where higher terrain blocks the way.
    Walk,
    Run,
    /// Jumps again whenever it lands, holding the jump key.
    Hop,
    RunHop,
}

const STYLES: [Style; 4] = [Style::Walk, Style::Run, Style::Hop, Style::RunHop];

/// Checks `level`; an empty result means everything is reachable and no bell rings by accident.
pub(crate) fn check(level: &Level) -> Vec<Problem> {
    let mut out = Vec::new();
    if MAX_RISE + EPS >= JUMP_HEIGHT || !bell::reachable() {
        out.push(Problem::JumpTooLow);
    }
    for pair in level.terrain.floors().windows(2) {
        let rise = (pair[1].y - pair[0].y).abs();
        if rise > MAX_RISE + EPS {
            out.push(Problem::Step { x: pair[1].x0, rise });
        }
    }
    for dir in [Facing::Right, Facing::Left] {
        for style in STYLES {
            let mut rung = |body: &Body, y_before: f32| {
                if let Some(object) = bell::rung(level, y_before, body) {
                    out.push(Problem::Rung { x: body.x(), object, dir, style });
                }
            };
            if let Some(x) = traverse(level, dir, style, &mut rung) {
                out.push(Problem::Stuck { x, dir, style });
            }
        }
    }
    for (k, o) in level.objects_by_ix() {
        if !rings_from_below(level, k, o.x) {
            out.push(Problem::BellOutOfReach { object: k });
        }
    }
    out
}

/// Whether a jump straight up from the middle of object `k`'s pedestal (at `x`) rings its bell.
fn rings_from_below(level: &Level, k: ObjectIx, x: f32) -> bool {
    let mut body = Body::default();
    body.place_on(level, x);
    let mut input = Input { dir: None, run: false, jump_held: true, jump_pressed: true };
    for _ in 0..(2.0 / DT) as usize {
        let y_before = body.y();
        body.step(level, input, DT);
        input.jump_pressed = false;
        if bell::rung(level, y_before, &body) == Some(k) {
            return true;
        }
        if body.grounded() && body.takeoff().is_none() {
            break;
        }
    }
    false
}

/// Moves from one end of `level` to the other, showing `each_step` the body after every step and the feet's height
/// before it; returns where the character got stuck, if it did.
fn traverse(level: &Level, dir: Facing, style: Style, each_step: &mut impl FnMut(&Body, f32)) -> Option<f32> {
    let margin = 1.0;
    let (from, to) = match dir {
        Facing::Right => (margin, level.width - margin),
        Facing::Left => (level.width - margin, margin),
    };
    let mut body = Body::default();
    body.place_on(level, from);
    let d = dir.sign();
    let steps = (level.width * SECONDS_PER_TILE / DT) as usize + 600;
    let hop = matches!(style, Style::Hop | Style::RunHop);
    for _ in 0..steps {
        let ahead = body.x() + d * (super::body::HALF_W + 0.3);
        let blocked = level.top(ahead, ahead) < body.y() - EPS;
        let press = body.grounded() && (hop || blocked);
        let input = Input {
            dir: Some(dir),
            run: matches!(style, Style::Run | Style::RunHop),
            jump_held: press || hop || (!body.grounded() && body.vy() < 0.0),
            jump_pressed: press,
        };
        let y_before = body.y();
        body.step(level, input, DT);
        each_step(&body, y_before);
        if (body.x() - to) * d >= 0.0 {
            return None;
        }
    }
    Some(body.x())
}
