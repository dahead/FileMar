//! The small clouds where the character or the search dog vanishes and appears again, when the way to a goal is too
//! far to run. With reduced motion there are none.

use super::render::{Canvas, put};
use crate::model::{Pace, Spot, TILE_PX};
use filemar_ui_base::geom::V2;
use filemar_view::art::mix;

const T: f32 = TILE_PX as f32;
/// How long a cloud shows (seconds).
const LASTS: f64 = 0.32;
/// Its balls: how many, how far they drift apart, and how large they are at first (pixels); how high over the feet its
/// middle is.
const BALLS: usize = 6;
const DRIFT: f32 = 11.0;
const RADIUS: f32 = 5.0;
const MIDDLE: f32 = 7.0;
const CLOUD: u32 = 0xFFF2F2F6;

/// A cloud and when it came.
#[derive(Clone, Copy)]
struct Puff {
    at: Spot,
    since: f64,
}

/// The clouds showing, and the time of this frame.
#[derive(Default)]
pub(crate) struct Puffs {
    shown: Vec<Puff>,
    now: f64,
}

impl Puffs {
    /// Someone vanished at `from` and appeared at `to`.
    pub(crate) fn jump(&mut self, from: Spot, to: Spot, pace: Pace) {
        let since = filemar_ui_base::anim::now();
        match pace {
            Pace::Moving => self.shown.extend([from, to].map(|at| Puff { at, since })),
            Pace::AtOnce => {}
        }
    }

    /// Moves on to the frame at `now`; returns whether one still shows.
    pub(crate) fn tick(&mut self, now: f64) -> bool {
        self.now = now;
        self.shown.retain(|p| now - p.since < LASTS);
        !self.shown.is_empty()
    }

    /// Paints them with the camera at `cam`.
    pub(super) fn paint(&self, c: &mut Canvas, cam: V2) {
        for p in &self.shown {
            let k = ((self.now - p.since) / LASTS).clamp(0.0, 1.0) as f32;
            let (x, y) = (p.at.x * T - cam.x, p.at.y * T - cam.y - MIDDLE);
            for ball in 0..BALLS {
                let angle = ball as f32 / BALLS as f32 * std::f32::consts::TAU;
                let away = DRIFT * k.sqrt();
                disk(c, (x + angle.cos() * away, y + angle.sin() * away), RADIUS * (1.0 - 0.6 * k), 1.0 - k * k);
            }
        }
    }
}

/// A disk of cloud, `alpha` of the way over what is there.
fn disk(c: &mut Canvas, (x, y): (f32, f32), r: f32, alpha: f32) {
    let reach = r.ceil() as i32;
    let (cx, cy) = (x.round() as i32, y.round() as i32);
    for dy in -reach..=reach {
        for dx in -reach..=reach {
            let (px, py) = (cx + dx, cy + dy);
            if (dx * dx + dy * dy) as f32 <= r * r && px >= 0 && py >= 0 && (px as usize) < c.w && (py as usize) < c.h {
                let under = c.px[py as usize * c.w + px as usize];
                put(c, px, py, mix(under, CLOUD, alpha));
            }
        }
    }
}
