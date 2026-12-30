//! The timeline's scenery, all of it still: the sky by age (deep night over the oldest side of the skyline, a dawn
//! glow at the horizon over the newest, where the stars fade), the faint silhouettes of the coarser unit behind the
//! towers (a year behind its months, as tall as the year's total, so a full year shows at a glance), the darker
//! ground under weekend days and night hours, and the warm lit windows of the files changed within the last day.
//! Nothing of it moves on its own; what it shows is found once per build of the towers (the windows once a minute).

use super::frame::Reach;
use super::{Frame, Timeline, fx};
use crate::model::{Ix, PosVec, SkyPos, TowerIx};
use crate::theme::{self as tm, SkyColors};
use filemar_fs::time::Timestamp;
use filemar_ui_base::geom::Rect;
use filemar_ui_base::text::{Painter, faded};
use filemar_ui_base::theme::mix;
use filemar_view::file_age::FileAge;
use filemar_view::view_cx::ViewMut;
use gpui::Rgba;

/// What the lit windows were found for: the build of the towers and the minute since the epoch.
#[derive(Clone, Copy, PartialEq, Eq)]
struct RecentKey {
    towers: super::TowersBuild,
    minute: i64,
}

/// Where a lit window stands in its segment: in its middle, or in its far corner where the segment shows its
/// content.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum WindowAt {
    Middle,
    Corner,
}

/// Which segments are lit windows, by position in the skyline's order and by tower, found for one build of the
/// towers and one minute.
#[derive(Default)]
pub(super) struct Recent {
    key: Option<RecentKey>,
    by_pos: PosVec<bool>,
    /// Whether each tower holds one, oldest tower first.
    towers: Vec<bool>,
}

impl Timeline {
    /// How new the skyline is at lane position `u`: 0 at its oldest tower, 1 at its newest.
    pub(super) fn newness(&self, u: f32) -> f32 {
        let len = self.sky.length();
        if len <= 0.0 { 1.0 } else { (u / len).clamp(0.0, 1.0) }
    }

    /// The strength of the dawn at lane position `u` (0 to 1): it gathers on the newest side.
    fn dawn(&self, u: f32) -> f32 {
        let k = self.newness(u);
        k * k
    }

    /// The sky's color at lane position `u`, `v` pixels from the axis (what a cut tower fades into and the
    /// spotlight dims towards).
    pub(super) fn sky_color(&self, c: &SkyColors, u: f32, v: f32) -> Rgba {
        let f = &self.frame;
        let base = fx::sky_at(f, c, v);
        let night = mix(base, Rgba { a: 1.0, ..c.night }, c.night.a * (1.0 - self.newness(u)));
        let reach = (f.sky_depth() * tm::DAWN_REACH).max(1.0);
        let dawn = c.dawn.a * self.dawn(u) * (1.0 - v / reach).max(0.0);
        mix(night, Rgba { a: 1.0, ..c.dawn }, dawn)
    }

    /// Whether the segment at position `pos` is a lit window.
    pub(super) fn window_at(&self, pos: SkyPos) -> bool {
        self.scenery.recent.by_pos.get(pos).copied().unwrap_or(false)
    }

    /// Whether tower `i` holds a lit window.
    pub(super) fn tower_lit(&self, i: TowerIx) -> bool {
        self.scenery.recent.towers.get(i.as_usize()).copied().unwrap_or(false)
    }
}

impl Timeline {
    /// Finds the lit windows (recently changed files) when the towers were built anew or a minute passed.
    pub(super) fn recent(&mut self, vcx: &mut ViewMut<'_>) {
        // Without the time zone's work: only the distance to the files' times counts.
        let now = Timestamp::now();
        let key = RecentKey { towers: self.towers.placed, minute: now.unix().div_euclid(60) };
        if self.scenery.recent.key == Some(key) {
            return;
        }
        let mut r = std::mem::take(&mut self.scenery.recent);
        r.key = Some(key);
        let by_pos = self.order(&vcx.read()).map_or(&[][..], |o| o.by_pos.as_slice());
        r.by_pos.set(by_pos.iter().map(|&i| {
            let it = vcx.core.listing().item(i);
            !it.is_dir() && FileAge::of(it.modified, now) == FileAge::Recent
        }));
        r.towers.clear();
        r.towers.extend(self.sky.towers().iter().map(|t| r.by_pos.of(t.positions()).contains(&true)));
        self.scenery.recent = r;
    }

    /// The sky by age over the plain sky, below the stars: deep night laid over the oldest side, fading out towards
    /// the newest, and the dawn glow rising from the horizon over the newest side (in slices along the view, each
    /// with the dawn of its middle).
    pub(super) fn paint_age(&self, pt: &mut Painter, c: &SkyColors) {
        let f = self.frame;
        if self.sky.is_empty() {
            return;
        }
        let depth = f.sky_depth();
        let len = self.sky.length();
        // Along the axis, newer to the right (down in the vertical view); across, the sky's top is away from it.
        let (along, across) = (f.age_angle(), f.sky_angle());
        let night = c.night;
        pt.rect(f.rect(-1e5, 0.0, 0.0, depth).intersect(f.area), 0.0, night);
        pt.gradient(f.rect(0.0, len, 0.0, depth), along, night, faded(night, 0.0));
        let reach = depth * tm::DAWN_REACH;
        let step = f.length() / tm::AGE_SLICES as f32;
        for k in 0..tm::AGE_SLICES {
            // Whole pixels, so neighboring slices leave no seam.
            let s0 = (f.start() + k as f32 * step).round();
            let s1 = (f.start() + (k + 1) as f32 * step).round();
            let (u0, u1) = (s0 - f.zero, s1 - f.zero);
            let alpha = c.dawn.a * self.dawn((u0 + u1) / 2.0);
            if alpha > 0.003 {
                let dawn = Rgba { a: 1.0, ..c.dawn };
                pt.gradient(f.rect(u0, u1, 0.0, reach), across, faded(dawn, 0.0), faded(dawn, alpha));
            }
        }
    }

    /// The stars, fading on the dawn side.
    pub(super) fn paint_stars(&self, pt: &mut Painter, c: &SkyColors, offset: f32) {
        fx::paint_stars(pt, &self.frame, c, offset, |u| self.dawn(u));
    }

    /// The coarser unit's silhouettes behind the towers: one per group in view, as tall as its total against the
    /// tallest group's, growing with the towers in a time travel. None where there is only one group.
    pub(super) fn paint_backdrop(&self, pt: &mut Painter, c: &SkyColors, now: f64) {
        let sky = &self.sky;
        if sky.groups().len() < 2 || sky.group_max() <= 0.0 {
            return;
        }
        let f = self.frame;
        let Reach { lo: u0, hi: u1 } = f.lane_range();
        let w = sky.bar();
        let side = (sky.pitch() - w).max(0.0) * tm::BACKDROP_SIDE;
        for g in sky.groups_of(sky.visible(u0 - w, u1)) {
            let (Some(first), Some(last)) = (sky.towers_of(g).first(), sky.towers_of(g).last()) else { continue };
            let (a, b) = (first.u - side, last.u + w + side);
            let grow = self.scenery.fx.grow(f.zero + (a + b) / 2.0, &f, now);
            let h = g.units / sky.group_max() * f.sky * tm::BACKDROP_SHARE * grow;
            if h >= 1.0 {
                pt.rect(f.rect(a, b, 0.0, h), 2.0, c.backdrop);
            }
        }
    }

    /// The darker ground under the towers of weekend days and night hours, one strip per run of such towers.
    pub(super) fn paint_ground_rest(&self, pt: &mut Painter, c: &SkyColors) {
        let f = self.frame;
        let Reach { lo: u0, hi: u1 } = f.lane_range();
        let (w, p) = (self.sky.bar(), self.sky.pitch());
        let strip = |pt: &mut Painter, a: f32, b: f32| {
            pt.rect(f.rect(a - p / 2.0, b + p / 2.0, -1e5, 0.0).intersect(f.area), 0.0, c.ground_rest);
        };
        // The run under way: the middles of its first and last tower.
        let mut run: Option<(f32, f32)> = None;
        for i in self.sky.visible(u0 - p, u1 + p) {
            let t = self.sky[i];
            let mid = t.u + w / 2.0;
            run = match (run, t.rest) {
                (Some((a, _)), true) if !t.after_jump => Some((a, mid)),
                (Some((a, b)), rest) => {
                    strip(pt, a, b);
                    rest.then_some((mid, mid))
                }
                (None, rest) => rest.then_some((mid, mid)),
            };
        }
        if let Some((a, b)) = run {
            strip(pt, a, b);
        }
    }
}

/// The lit window of a recently changed file in its segment `along` × `up`; `halo` adds a faint glow around it
/// (dark themes).
pub(super) fn paint_window(
    pt: &mut Painter,
    f: &Frame,
    Reach { lo: a, hi: b }: Reach,
    Reach { lo: v0, hi: v1 }: Reach,
    color: Rgba,
    at: WindowAt,
    halo: bool,
) {
    let (w, h) = (b - a, v1 - v0);
    let ww = (w * tm::WINDOW_SHARE).clamp(tm::WINDOW_MIN, tm::WINDOW_MAX).min(w);
    let wh = (ww * 1.3).min(h * 0.6).max(tm::WINDOW_MIN.min(h));
    let (wa, wv) = match at {
        WindowAt::Corner => (b - ww - tm::DETAIL_PAD, (v1 - wh - tm::DETAIL_PAD).max(v0)),
        WindowAt::Middle => (a + (w - ww) / 2.0, v0 + (h - wh) / 2.0),
    };
    let r = f.rect(wa, wa + ww, wv, wv + wh);
    if halo {
        let grow = filemar_ui_base::geom::v2(tm::WINDOW_HALO, tm::WINDOW_HALO);
        pt.rect(Rect::from_min_max(r.min - grow, r.max + grow), tm::WINDOW_HALO, faded(color, 0.25));
    }
    pt.rect(r, 0.5, color);
}
