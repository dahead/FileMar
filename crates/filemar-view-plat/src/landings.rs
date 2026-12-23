//! How a landing feels: the character is squashed for a moment and the platform it came down on gives by a pixel,
//! with what stands on it (the dust it raises is one of the [`Puffs`]). With reduced motion there is none of it.

use super::puffs::Puffs;
use crate::model::{Level, Pace, Platform, Spot, Touchdown};
use filemar_ui_base::geom::{V2, v2};

/// The slowest fall that is felt, and the one felt most (tiles per second).
const SOFT: f32 = 9.0;
const HARD: f32 = 24.0;
/// How long the character is squashed and the platform gives (seconds).
const SQUASH: f64 = 0.16;
const GIVE: f64 = 0.11;
/// How much lower and wider the character is at most, as a share of its size.
const LOWER: f32 = 0.28;
const WIDER: f32 = 0.2;
/// How far a platform gives (pixels).
const GIVES: f32 = 1.0;

/// A landing: when, how hard (0 to 1), and the platform it was on (`None`: the ground, which does not give).
struct Landing {
    since: f64,
    force: f32,
    platform: Option<Platform>,
}

/// The last landing, and the time of this frame.
#[derive(Default)]
pub(crate) struct Landings {
    last: Option<Landing>,
    now: f64,
}

impl Landings {
    /// The character came down in `level` at `now`.
    pub(crate) fn land(&mut self, level: &Level, down: Touchdown, now: f64, pace: Pace, puffs: &mut Puffs) {
        match pace {
            Pace::Moving if down.speed >= SOFT => {
                let force = ((down.speed - SOFT) / (HARD - SOFT)).clamp(0.0, 1.0);
                puffs.dust(down.at);
                self.last = Some(Landing { since: now, force, platform: level.platform_under(down.at) });
            }
            Pace::Moving | Pace::AtOnce => {}
        }
    }

    /// Moves on to the frame at `now`; returns whether the last landing is still felt.
    pub(crate) fn tick(&mut self, now: f64) -> bool {
        self.now = now;
        self.last.take_if(|l| now - l.since >= SQUASH.max(GIVE));
        self.last.is_some()
    }

    /// The character's width and height as shares of its own.
    pub(crate) fn squash(&self) -> V2 {
        self.last.as_ref().map_or(v2(1.0, 1.0), |l| {
            let left = 1.0 - ((self.now - l.since) / SQUASH).clamp(0.0, 1.0) as f32;
            let k = left * (0.5 + 0.5 * l.force);
            v2(1.0 + WIDER * k, 1.0 - LOWER * k)
        })
    }

    /// How far what stands at `spot`, or the platform there, is pressed down (level pixels).
    pub(crate) fn give(&self, spot: Spot) -> f32 {
        let gives = |l: &Landing| self.now - l.since < GIVE && l.platform.is_some_and(|p| p.bears(spot));
        if self.last.as_ref().is_some_and(gives) { GIVES } else { 0.0 }
    }
}
