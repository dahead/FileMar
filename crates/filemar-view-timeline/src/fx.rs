//! The timeline's sky, ground and transitions. The sky is a clear gradient with fixed stars that move slower than
//! the skyline when it scrolls (depth); the ground below the axis is plain, behind the labels. Only transitions
//! move on their own: the time travel when a folder, a unit or the view comes in (a flash, light streaks rushing
//! along the axis, both stronger for a new folder, the towers growing out of the horizon), the camera glide's
//! weaker streaks and a hovered tower's glow. An idle timeline draws nothing; with reduced motion the transitions
//! are left out.

use super::Frame;
use super::Timeline;
use crate::theme::{self as tm, SkyColors};
use filemar_core::step::Step;
use filemar_ui_base::anim::Anim;
use filemar_ui_base::text::{Painter, faded};
use filemar_ui_base::theme::mix;
use filemar_view::view_cx::ViewMut;
use gpui::Rgba;

/// What a time travel brings in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Travel {
    /// A new folder (or the view coming in): with the full flash and streaks.
    NewFolder,
    /// Another unit, or the view turned.
    NewUnit,
}

impl Travel {
    /// How strong its streaks are.
    fn strength(self) -> f32 {
        match self {
            Travel::NewFolder => 1.0,
            Travel::NewUnit => 0.6,
        }
    }

    /// How bright its flash gets at the most.
    fn flash_peak(self, c: &SkyColors) -> f32 {
        match self {
            Travel::NewFolder => c.flash_strong,
            Travel::NewUnit => 0.22,
        }
    }

    /// The travel when this one and `other` wait together: a new folder wins.
    fn with(self, other: Travel) -> Travel {
        match (self, other) {
            (Travel::NewUnit, Travel::NewUnit) => Travel::NewUnit,
            _ => Travel::NewFolder,
        }
    }
}

/// The time travel under way.
#[derive(Clone, Copy)]
struct Trip {
    start: f64,
    /// Screen position along the axis where it lands.
    at: f32,
    travel: Travel,
}

/// Light streaks rushing along the axis: when they started, the way they rush ([`Step::Next`]: towards the newer
/// side) and how strong they are.
#[derive(Clone, Copy)]
struct Streaks {
    start: f64,
    toward: Step,
    strength: f32,
}

#[derive(Default)]
pub(super) struct Effects {
    trip: Option<Trip>,
    streaks: Option<Streaks>,
    /// A travel waiting for the first towers (the folder is still being read).
    pending: Option<Travel>,
    /// The hovered tower and its glow.
    pub(crate) glow_tower: Option<usize>,
    pub(crate) glow: Anim,
}

impl Effects {
    /// How far a tower at screen position `along` has grown out of the horizon (0…1).
    pub(super) fn grow(&self, along: f32, frame: &Frame, now: f64) -> f32 {
        let Some(t) = self.trip else { return 1.0 };
        let dist = ((along - t.at).abs() / frame.length().max(1.0)).min(1.0);
        let k = (((now - t.start) as f32 - tm::GROW_STAGGER * dist) / tm::GROW).clamp(0.0, 1.0);
        1.0 - (1.0 - k).powi(3)
    }

    /// Whether something still moves (another frame is needed); a travel that is over is dropped.
    pub(super) fn moving(&mut self, now: f64, glow_duration: f32) -> bool {
        if self.trip.is_some_and(|t| (now - t.start) as f32 > tm::TRAVEL.max(tm::FLASH)) {
            self.trip = None;
        }
        if self.streaks.is_some_and(|s| (now - s.start) as f32 > tm::STREAKS) {
            self.streaks = None;
        }
        self.trip.is_some() || self.streaks.is_some() || self.glow.is_moving(now, glow_duration)
    }

    /// Light streaks rush along the axis `toward` the newer ([`Step::Next`]) or the older side, `strength` strong (a
    /// new folder's are 1).
    pub(super) fn rush(&mut self, toward: Step, strength: f32, now: f64) {
        self.streaks = Some(Streaks { start: now, toward, strength });
    }

    /// The pointer moved onto another tower (or off the towers).
    pub(super) fn hover(&mut self, tower: Option<usize>, now: f64, glow_duration: f32) {
        if tower == self.glow_tower {
            return;
        }
        self.glow_tower = tower;
        self.glow.snap(0.0);
        if tower.is_some() {
            self.glow.set(1.0, now, glow_duration);
        }
    }
}

impl Timeline {
    /// Starts the time `travel`, landing at screen position `landing` along the axis, else on the cursor item's
    /// tower or the newest one. Waits while there are no towers yet.
    pub(super) fn travel(&mut self, vcx: &mut ViewMut<'_>, travel: Travel, landing: Option<f32>, cx: &gpui::App) {
        let fx = &mut self.scenery.fx;
        if filemar_ui_base::anim::transitions_off(vcx.host().settings(cx)) {
            (fx.trip, fx.pending, fx.streaks) = (None, None, None);
            return;
        }
        if self.sky.is_empty() {
            fx.pending = Some(fx.pending.map_or(travel, |p| p.with(travel)));
            return;
        }
        fx.pending = None;
        let f = self.frame;
        let tower = vcx
            .core
            .sel()
            .cursor()
            .and_then(|c| self.pos_of(&vcx.read(), c))
            .and_then(|p| self.sky.tower_of(p))
            .or_else(|| self.sky.towers().len().checked_sub(1));
        let at = landing
            .or_else(|| tower.map(|i| f.zero + self.sky.towers()[i].u + self.bar() / 2.0))
            .unwrap_or((f.start() + f.end()) / 2.0)
            .clamp(f.start(), f.end());
        let now = filemar_ui_base::anim::now();
        let fx = &mut self.scenery.fx;
        fx.trip = Some(Trip { start: now, at, travel });
        fx.rush(Step::Next, travel.strength(), now);
    }

    /// A travel that waited for the first towers.
    pub(super) fn pending_travel(&self) -> Option<Travel> {
        self.scenery.fx.pending
    }
}

/// A number in 0…1 from `i` and `k`, the same for every frame.
fn hash(i: u32, k: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B1) ^ k.wrapping_mul(0x85EB_CA77);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

/// How far the sky reaches from the axis (pixels).
pub(super) fn sky_depth(f: &Frame) -> f32 {
    if f.vertical { f.area.right() - f.axis } else { f.axis - f.area.top() }
}

/// The sky's color at `v` pixels from the axis (where a cut tower fades into it).
pub(super) fn sky_at(f: &Frame, c: &SkyColors, v: f32) -> Rgba {
    mix(c.sky_horizon, c.sky_top, (v / sky_depth(f).max(1.0)).clamp(0.0, 1.0))
}

/// The sky above the axis and the plain ground below it.
pub(super) fn paint_sky(pt: &mut Painter, f: &Frame, c: &SkyColors) {
    let a = f.area;
    let depth = sky_depth(f);
    // Towers grow to the right in the vertical view: the sky's top is the right edge.
    let angle = if f.vertical { 270.0 } else { 180.0 };
    let sky = f.rect(-1e5, 1e5, 0.0, depth).intersect(a);
    let ground = f.rect(-1e5, 1e5, -1e5, 0.0).intersect(a);
    pt.gradient(sky, angle, c.sky_top, c.sky_horizon);
    pt.rect(ground, 0.0, c.ground);
}

/// The stars. `offset` is the scroll offset along the axis (the stars follow it slowly); `age(u)` is how new the
/// skyline is at lane position `u` (0 to 1), where the dawn makes them fade.
pub(super) fn paint_stars(pt: &mut Painter, f: &Frame, c: &SkyColors, offset: f32, age: impl Fn(f32) -> f32) {
    let depth = sky_depth(f);
    let count = ((f.length() * depth * tm::STARS_PER_MPX / 1e6) as u32).min(900);
    let span = f.length() + 200.0;
    let base = c.stars;
    for i in 0..count {
        let along = f.start() - 100.0 + (hash(i, 1) * span - offset * tm::STAR_PARALLAX).rem_euclid(span);
        let v = 4.0 + hash(i, 2) * (depth - 4.0);
        let size = hash(i, 3);
        let radius = 0.45 + size * size * size * 1.15;
        let alpha = (0.22 + hash(i, 4) * 0.7) * base * (1.0 - tm::STAR_DAWN_FADE * age(along - f.zero));
        pt.circle_filled(f.point(along - f.zero, v), radius, faded(c.star, alpha));
    }
}

/// The horizon: a fine line with a soft glow.
pub(super) fn paint_horizon(pt: &mut Painter, f: &Frame, c: &SkyColors) {
    for (half, alpha) in [(3.5, 0.06), (1.5, 0.14), (0.5, 0.85)] {
        let r = f.rect(-1e5, 1e5, -half, half).intersect(f.area);
        pt.rect(r, 0.0, faded(c.axis, alpha));
    }
}

/// The light streaks of a time travel or a glide, rushing along the axis.
pub(super) fn paint_streaks(pt: &mut Painter, f: &Frame, c: &SkyColors, fx: &Effects, now: f64) {
    let Some(s) = fx.streaks else { return };
    let k = ((now - s.start) as f32 / tm::STREAKS).clamp(0.0, 1.0);
    if k >= 1.0 {
        return;
    }
    let strength = s.strength;
    let color = c.streak;
    for j in 0..tm::STREAK_COUNT as u32 {
        let v = hash(j, 6) * f.sky;
        let speed = 0.5 + hash(j, 7);
        let along = f.start() + hash(j, 8) * f.length() + s.toward.sign() * k * f.length() * 0.5 * speed;
        let len = (1.0 - k) * (1.0 - k) * (60.0 + hash(j, 9) * 220.0) * strength;
        let width = if hash(j, 10) < 0.3 { 1.5 } else { 1.0 };
        let u = along - f.zero;
        // The tail trails behind the head.
        let (a, b) = match s.toward {
            Step::Previous => (u, u + len),
            Step::Next => (u - len, u),
        };
        let r = f.rect(a, b, v - width / 2.0, v + width / 2.0);
        pt.rect(r, 0.0, faded(color, (1.0 - k) * 0.6 * strength));
    }
}

/// The flash over the whole view (stronger for a new folder).
pub(super) fn paint_flash(pt: &mut Painter, f: &Frame, c: &SkyColors, fx: &Effects, now: f64) {
    let Some(t) = fx.trip else { return };
    let e = (now - t.start) as f32;
    if e < tm::FLASH {
        let rise = 0.05;
        let a = if e < rise { e / rise } else { (1.0 - (e - rise) / (tm::FLASH - rise)).powi(2) };
        let peak = t.travel.flash_peak(c);
        pt.rect(f.area, 0.0, faded(c.flash, a * peak));
    }
}
