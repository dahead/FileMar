//! The reachability check of a generated level, a pure function over it: no two neighboring floors differ by more
//! than a step, a step is lower than the highest jump, and the character gets from one end to the other and back
//! by walking, running and hopping the way a player and click-to-move do (jumping where higher terrain blocks it).
//! Debug builds run it on every level they build and report what fails.

use super::body::{Body, Input, JUMP_HEIGHT};
use super::level::Level;
use super::terrain::{EPS, MAX_RISE};

/// Seconds per simulated step, and the most simulated time per tile of the level.
const DT: f32 = 1.0 / 60.0;
const SECONDS_PER_TILE: f32 = 0.6;

/// What the check found wrong.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Problem {
    /// Two neighboring floors meet at `x` with `rise` tiles between them.
    Step { x: f32, rise: f32 },
    /// The highest jump does not clear a step.
    JumpTooLow,
    /// Moving in direction `dir` (in the given style) the character got stuck at `x`.
    Stuck { x: f32, dir: i8, style: Style },
}

/// How a traversal moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// Jumps only where higher terrain blocks the way.
    Walk,
    Run,
    /// Jumps again whenever it lands, holding the jump key.
    Hop,
    RunHop,
}

const STYLES: [Style; 4] = [Style::Walk, Style::Run, Style::Hop, Style::RunHop];

/// Checks `level`; `each_step` sees the body after every simulated step of the traversals and the feet's height
/// before it (the bells' check uses it to find a bell rung on the way). An empty result means everything is
/// reachable.
pub fn check(level: &Level, mut each_step: impl FnMut(&Body, f32)) -> Vec<Problem> {
    let mut out = Vec::new();
    if MAX_RISE + EPS >= JUMP_HEIGHT {
        out.push(Problem::JumpTooLow);
    }
    for pair in level.terrain.floors.windows(2) {
        let rise = (pair[1].y - pair[0].y).abs();
        if rise > MAX_RISE + EPS {
            out.push(Problem::Step { x: pair[1].x0, rise });
        }
    }
    for dir in [1i8, -1] {
        for style in STYLES {
            if let Some(x) = traverse(level, dir, style, &mut each_step) {
                out.push(Problem::Stuck { x, dir, style });
            }
        }
    }
    out
}

/// Moves from one end of `level` to the other; returns where the character got stuck, if it did.
fn traverse(level: &Level, dir: i8, style: Style, each_step: &mut impl FnMut(&Body, f32)) -> Option<f32> {
    let margin = 1.0;
    let (from, to) = if dir > 0 { (margin, level.width - margin) } else { (level.width - margin, margin) };
    let mut body = Body::default();
    body.place_on(level, from);
    let d = f32::from(dir);
    let steps = (level.width * SECONDS_PER_TILE / DT) as usize + 600;
    let hop = matches!(style, Style::Hop | Style::RunHop);
    for _ in 0..steps {
        let ahead = body.x + d * (super::body::HALF_W + 0.3);
        let blocked = level.top(ahead, ahead) < body.y - EPS;
        let press = body.grounded && (hop || blocked);
        let input = Input {
            dir: d,
            run: matches!(style, Style::Run | Style::RunHop),
            jump_held: press || hop || (!body.grounded && body.vy < 0.0),
            jump_pressed: press,
        };
        let y_before = body.y;
        body.step(level, input, DT);
        each_step(&body, y_before);
        if (body.x - to) * d >= 0.0 {
            return None;
        }
    }
    Some(body.x)
}
