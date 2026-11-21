//! The timeline's sky, water and transitions. The sky is a clear gradient with fixed stars that move slower than
//! the skyline when it scrolls (depth); the water below the axis fades the reflection out and lays still stripes
//! over it. Only transitions move on their own: the time travel when a folder, a unit or the view comes in (a
//! flash, light streaks rushing along the axis, a lightning bolt into the tower it lands on for a new folder, the
//! towers growing out of the horizon) and a hovered tower's glow with its reflection rippling for a moment. An idle
//! timeline draws nothing; with reduced motion the transitions are left out.

use super::super::FileList;
use super::super::geom::{Rect, V2, v2};
use super::super::text::{Painter, faded};
use super::Frame;
use crate::anim::Anim;
use crate::shared::Shared;
use crate::theme::timeline::{self as tm, SkyColors};

/// The time travel under way.
#[derive(Clone, Copy)]
struct Travel {
    start: f64,
    /// Screen position along the axis where it lands.
    at: f32,
    /// A new folder: with the lightning bolt and the full flash.
    bolt: bool,
}

#[derive(Default)]
pub(super) struct Effects {
    travel: Option<Travel>,
    /// A travel waiting for the first towers (the folder is still being read).
    pending: Option<bool>,
    /// The hovered tower, its glow and the start of its ripple.
    pub glow_tower: Option<usize>,
    pub glow: Anim,
    ripple: Option<f64>,
}

impl Effects {
    /// How far a tower at screen position `along` has grown out of the horizon (0…1).
    pub fn grow(&self, along: f32, frame: &Frame, now: f64) -> f32 {
        let Some(t) = self.travel else { return 1.0 };
        let dist = ((along - t.at).abs() / frame.length().max(1.0)).min(1.0);
        let k = (((now - t.start) as f32 - tm::GROW_STAGGER * dist) / tm::GROW).clamp(0.0, 1.0);
        1.0 - (1.0 - k).powi(3)
    }

    /// The ripple of the hovered tower's reflection: its progress (0…1) while it runs.
    pub fn ripple(&self, now: f64) -> Option<f32> {
        let k = ((now - self.ripple?) as f32) / tm::RIPPLE;
        (k < 1.0).then_some(k.max(0.0))
    }

    /// Whether something still moves (another frame is needed); a travel that is over is dropped.
    pub fn moving(&mut self, now: f64, glow_duration: f32) -> bool {
        if self.travel.is_some_and(|t| (now - t.start) as f32 > tm::TRAVEL.max(tm::FLASH)) {
            self.travel = None;
        }
        if self.ripple(now).is_none() {
            self.ripple = None;
        }
        self.travel.is_some() || self.ripple.is_some() || self.glow.is_moving(now, glow_duration)
    }

    /// The pointer moved onto another tower (or off the towers).
    pub fn hover(&mut self, tower: Option<usize>, now: f64, glow_duration: f32, transitions: bool) {
        if tower == self.glow_tower {
            return;
        }
        self.glow_tower = tower;
        self.glow.snap(0.0);
        self.ripple = None;
        if tower.is_some() {
            self.glow.set(1.0, now, glow_duration);
            if transitions {
                self.ripple = Some(now);
            }
        }
    }
}

impl FileList {
    /// Starts the time travel (`new_folder`: with the lightning), landing at screen position `landing` along the
    /// axis, else on the cursor item's tower or the newest one. Waits while there are no towers yet.
    pub(super) fn timeline_travel(&mut self, new_folder: bool, landing: Option<f32>, cx: &gpui::App) {
        let fx = &mut self.timeline.fx;
        if crate::anim::transitions_off(&Shared::get(cx).settings) {
            (fx.travel, fx.pending) = (None, None);
            return;
        }
        if self.timeline.sky.is_empty() {
            fx.pending = Some(new_folder || fx.pending == Some(true));
            return;
        }
        fx.pending = None;
        let tl = &self.timeline;
        let f = tl.frame;
        let tower = self
            .sel
            .cursor
            .and_then(|c| self.timeline_pos_of(c))
            .and_then(|p| tl.sky.tower_of(p))
            .or_else(|| tl.sky.towers.len().checked_sub(1));
        let at = landing
            .or_else(|| tower.map(|i| f.zero + tl.sky.towers[i].u + tl.bar() / 2.0))
            .unwrap_or((f.start() + f.end()) / 2.0)
            .clamp(f.start(), f.end());
        self.timeline.fx.travel = Some(Travel { start: crate::anim::now(), at, bolt: new_folder });
    }

    /// A travel that waited for the first towers.
    pub(super) fn timeline_pending_travel(&self) -> Option<bool> {
        self.timeline.fx.pending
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

/// The sky above the axis and the water below it, with the stars and their faint reflection. `offset` is the
/// scroll offset along the axis (the stars follow it slowly).
pub(super) fn paint_sky(pt: &mut Painter, f: &Frame, c: &SkyColors, offset: f32) {
    let a = f.area;
    let (angle, sky, sea) = if f.vertical {
        // Towers grow to the right: the sky's top is the right edge.
        (270.0, f.rect(-1e5, 1e5, 0.0, a.right() - f.axis), f.rect(-1e5, 1e5, -(f.axis - a.left()), 0.0))
    } else {
        (180.0, f.rect(-1e5, 1e5, 0.0, f.axis - a.top()), f.rect(-1e5, 1e5, -(a.bottom() - f.axis), 0.0))
    };
    let (sky, sea) = (sky.intersect(a), sea.intersect(a));
    pt.gradient(sky, angle, c.sky_top, c.sky_horizon);
    pt.gradient(sea, angle, c.sea_top, c.sea_bottom);
    let depth = if f.vertical { a.right() - f.axis } else { f.axis - a.top() };
    let count = ((f.length() * depth * tm::STARS_PER_MPX / 1e6) as u32).min(900);
    let span = f.length() + 200.0;
    let base = if c.is_dark() { 1.0 } else { 0.3 };
    for i in 0..count {
        let along = f.start() - 100.0 + (hash(i, 1) * span - offset * tm::STAR_PARALLAX).rem_euclid(span);
        let v = 4.0 + hash(i, 2) * (depth - 4.0);
        let size = hash(i, 3);
        let radius = 0.45 + size * size * size * 1.15;
        let alpha = (0.22 + hash(i, 4) * 0.7) * base;
        let u = along - f.zero;
        pt.circle_filled(f.point(u, v), radius, faded(c.star, alpha));
        let mirrored = v * tm::REFLECTION;
        if mirrored < f.sea {
            pt.circle_filled(f.point(u, -mirrored), radius * 0.8, faded(c.star, alpha * 0.22));
        }
    }
}

/// The water over the reflection: it fades into the deep, with still stripes.
pub(super) fn paint_water(pt: &mut Painter, f: &Frame, c: &SkyColors) {
    let a = f.area;
    let (angle, sea) = if f.vertical {
        (270.0, f.rect(-1e5, 1e5, -(f.axis - a.left()), 0.0))
    } else {
        (180.0, f.rect(-1e5, 1e5, -(a.bottom() - f.axis), 0.0))
    };
    let sea = sea.intersect(a);
    pt.gradient(sea, angle, faded(c.sea_top, 0.0), c.sea_bottom);
    let stripe = faded(c.sea_top, 0.5);
    let mut d = tm::STRIPE_PERIOD;
    while d < f.sea {
        let r = if f.vertical {
            Rect::from_min_max(v2(f.axis - d - tm::STRIPE_WIDTH, a.top()), v2(f.axis - d, a.bottom()))
        } else {
            Rect::from_min_max(v2(a.left(), f.axis + d), v2(a.right(), f.axis + d + tm::STRIPE_WIDTH))
        };
        pt.rect(r, 0.0, stripe);
        d += tm::STRIPE_PERIOD;
    }
}

/// The horizon: a fine line with a soft glow.
pub(super) fn paint_horizon(pt: &mut Painter, f: &Frame, c: &SkyColors) {
    for (half, alpha) in [(3.5, 0.06), (1.5, 0.14), (0.5, 0.85)] {
        let r = f.rect(-1e5, 1e5, -half, half).intersect(f.area);
        pt.rect(r, 0.0, faded(c.axis, alpha));
    }
}

/// The light streaks of a time travel, rushing along the axis towards the newer side.
pub(super) fn paint_streaks(pt: &mut Painter, f: &Frame, c: &SkyColors, fx: &Effects, now: f64) {
    let Some(t) = fx.travel else { return };
    let k = ((now - t.start) as f32 / tm::STREAKS).clamp(0.0, 1.0);
    if k >= 1.0 {
        return;
    }
    let strength = if t.bolt { 1.0 } else { 0.6 };
    let color = if c.is_dark() { c.flash } else { c.axis };
    for j in 0..tm::STREAK_COUNT as u32 {
        let v = if hash(j, 5) < 0.75 { hash(j, 6) * f.sky } else { -hash(j, 6) * f.sea * 0.8 };
        let speed = 0.5 + hash(j, 7);
        let along = f.start() + hash(j, 8) * f.length() + k * f.length() * 0.5 * speed;
        let len = (1.0 - k) * (1.0 - k) * (60.0 + hash(j, 9) * 220.0) * strength;
        let width = if hash(j, 10) < 0.3 { 1.5 } else { 1.0 };
        let u = along - f.zero;
        let r = f.rect(u - len, u, v - width / 2.0, v + width / 2.0);
        pt.rect(r, 0.0, faded(color, (1.0 - k) * 0.6 * strength));
    }
}

/// The lightning bolt into the tower a new folder lands on, and the flash over the whole view.
pub(super) fn paint_flash(pt: &mut Painter, f: &Frame, c: &SkyColors, fx: &Effects, now: f64) {
    let Some(t) = fx.travel else { return };
    let e = (now - t.start) as f32;
    if t.bolt && e < tm::BOLT {
        let a = (1.0 - e / tm::BOLT).powf(1.5);
        let seed = (t.start * 1000.0) as u32;
        let u = t.at - f.zero;
        let top = f.sky + tm::TOP_PAD * 0.5;
        let mut points: [V2; 9] = [V2::default(); 9];
        for (n, p) in points.iter_mut().enumerate() {
            let s = n as f32 / 8.0;
            // Wide jags up in the sky, none where it strikes.
            let jag = if n == 0 || n == 8 { 0.0 } else { (hash(seed, n as u32) - 0.5) * 34.0 * (1.0 - s * 0.7) };
            *p = f.point(u + jag, top * (1.0 - s));
        }
        pt.polyline(&points, 6.0, faded(c.flash, 0.2 * a));
        pt.polyline(&points, 1.6, faded(c.flash, 0.95 * a));
        pt.circle_filled(f.point(u, 0.0), 4.0 + 18.0 * (e / tm::BOLT), faded(c.flash, 0.45 * a));
    }
    if e < tm::FLASH {
        let rise = 0.05;
        let a = if e < rise { e / rise } else { (1.0 - (e - rise) / (tm::FLASH - rise)).powi(2) };
        let peak = match (t.bolt, c.is_dark()) {
            (true, true) => 0.5,
            (true, false) => 0.4,
            (false, _) => 0.22,
        };
        pt.rect(f.area, 0.0, faded(c.flash, a * peak));
    }
}
