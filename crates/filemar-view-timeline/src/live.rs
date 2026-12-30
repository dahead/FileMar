//! The watcher's changes in the timeline: a new item's segment grows into its tower from below with a spark at its
//! front, a deleted one crumbles into pieces that fall to the ground, and one that left for a folder of the shown
//! folder flies there as a light point (the folder a drop went to shortly before, else the one folder the same batch
//! of changes touched). A rename (gone and new with the same time, size and kind) does neither. Taken from the
//! skyline as it stood before the change, placed by the time of its tower (towers move when others come or go), and
//! only for what is in view; none of it runs with reduced motion, and nothing is drawn once it is over.

use super::Frame;
use super::Timeline;
use super::frame::Reach;
use super::fx::noise;
use crate::model::{Skyline, StackClass, When};
use crate::theme::{self as tm, SkyColors};
use filemar_fs::listing::Applied;
use filemar_fs::listing::ItemIx;
use filemar_fs::listing::Row;
use filemar_ui_base::geom::{V2, v2};
use filemar_ui_base::text::{Painter, faded};
use filemar_view::core::ItemRef;
use filemar_view::item_fingerprint::{Arrivals, ItemFingerprint};
use filemar_view::view_cx::{ViewMut, ViewRead};
use gpui::Rgba;

/// A deleted segment crumbling: where it stood (its tower's time, its extent along the axis from the tower's start and
/// away from the axis) and its color.
#[derive(Clone, Copy)]
struct Fall {
    start: f64,
    time: When,
    lane: Reach,
    v: Reach,
    color: Rgba,
    seed: u32,
}

/// A segment flying into a folder: where it started (its tower's time, its middle along the axis from the tower's start
/// and away from the axis) and the folder.
#[derive(Clone, Copy)]
struct Flight {
    start: f64,
    time: When,
    u: f32,
    v: f32,
    color: Rgba,
    folder: ItemRef,
}

/// A new item growing into its tower, and when it came.
#[derive(Clone, Copy)]
struct Grow {
    item: ItemRef,
    start: f64,
}

/// The folder a drop went to last, and when.
#[derive(Clone, Copy)]
struct DropHint {
    folder: ItemRef,
    at: f64,
}

#[derive(Default)]
pub(super) struct Live {
    grows: Vec<Grow>,
    falls: Vec<Fall>,
    flights: Vec<Flight>,
    drop_hint: Option<DropHint>,
}

impl Live {
    /// Whether something still moves (another frame is needed); what is over is dropped.
    pub(super) fn moving(&mut self, now: f64) -> bool {
        let age = |start: f64| (now - start) as f32;
        self.grows.retain(|g| age(g.start) < tm::LIVE_GROW.max(tm::LIVE_SPARK));
        self.falls.retain(|f| age(f.start) < tm::LIVE_CRUMBLE);
        self.flights.retain(|f| age(f.start) < tm::LIVE_FLIGHT);
        !(self.grows.is_empty() && self.falls.is_empty() && self.flights.is_empty())
    }

    /// Keeps the newest of a flood of changes.
    fn trim(&mut self) {
        let cut = |n: usize| n.saturating_sub(2 * tm::LIVE_MAX);
        self.grows.drain(..cut(self.grows.len()));
        self.falls.drain(..cut(self.falls.len()));
        self.flights.drain(..cut(self.flights.len()));
    }
}

/// The lane position of the tower standing at `time`: its own, or between its neighbors where it is gone.
fn lane_u(sky: &Skyline, time: When) -> Option<f32> {
    let pitch = sky.pitch();
    Some(match sky.around_time(time) {
        (_, Some(t)) if t.when == time => t.u,
        (Some(a), Some(b)) => (a.u + b.u) / 2.0,
        (Some(a), None) => a.u + pitch,
        (None, Some(b)) => b.u - pitch,
        (None, None) => return None,
    })
}

impl Timeline {
    /// A drag is over the timeline: `row` is the folder a drop would go into (`None`: none).
    pub(crate) fn note_drop(&mut self, vcx: &mut ViewMut<'_>, row: Option<Row>) {
        let hint = row
            .and_then(|r| r.item(vcx.core.shown().view()))
            .map(|item| DropHint { folder: vcx.core.content().item_ref(item), at: filemar_ui_base::anim::now() });
        self.scenery.live.drop_hint = hint;
    }

    /// The watcher changed the shown folder: called after `applied` reached the listing and before the view and
    /// the towers are built anew, so the skyline still shows what was there.
    pub(super) fn changes(&mut self, vcx: &mut ViewMut<'_>, applied: &Applied) {
        if !(vcx.core.mode() == crate::MODE) || self.sky.is_empty() {
            return;
        }
        if self.prefs.motion.transitions_off() {
            return;
        }
        let now = filemar_ui_base::anim::now();
        let arrivals = Arrivals::of(applied, tm::LIVE_MAX, |i| {
            ItemFingerprint::with_time(vcx.core.listing().item(i), self.item_time(&vcx.read(), i))
        });
        let is_folder = |i: ItemIx| vcx.core.listing().item(i).is_dir();
        let hint = self
            .scenery
            .live
            .drop_hint
            .filter(|h| now - h.at < tm::LIVE_DROP_HINT)
            .and_then(|h| vcx.core.content().resolve(h.folder));
        let mut touched = applied.updated.iter().copied().filter(|&i| is_folder(i));
        let single = match (touched.next(), touched.next()) {
            (Some(one), None) => Some(one),
            _ => None,
        };
        let target = hint.or(single).filter(|&i| is_folder(i) && self.pos_of(&vcx.read(), i).is_some());
        let colors = SkyColors::new(vcx.core.palette());
        let Reach { lo: u0, hi: u1 } = self.frame.lane_range();
        let mut falls = Vec::new();
        let mut flights = Vec::new();
        for item in arrivals.removed() {
            if target == Some(item) {
                continue;
            }
            let Some(pos) = self.pos_of(&vcx.read(), item) else { continue };
            let Some(i) = self.sky.column_of(pos) else { continue };
            let tower = self.sky[self.sky[i].tower];
            let Reach { lo: a, hi: b } = self.lane_of(i);
            if b < u0 || a > u1 {
                continue;
            }
            let lane = Reach { lo: a - tower.u, hi: b - tower.u };
            let Reach { lo: v0, hi: v1 } = self.span(pos, self.stand(i, 1.0));
            let color = match self.sky.class(pos) {
                StackClass::Folder => self.folder_color(&vcx.read(), item, &colors),
                class @ StackClass::File(_) => colors.segment(class),
            };
            match target {
                Some(folder) => {
                    let folder = vcx.core.content().item_ref(folder);
                    let (u, v) = ((lane.lo + lane.hi) / 2.0, (v0 + v1) / 2.0);
                    flights.push(Flight { start: now, time: tower.when, u, v, color, folder })
                }
                None => falls.push(Fall {
                    start: now,
                    time: tower.when,
                    lane,
                    v: Reach { lo: v0, hi: v1 },
                    color,
                    seed: item.as_u32(),
                }),
            }
        }
        let grows = arrivals.added().map(|item| Grow { item: vcx.core.content().item_ref(item), start: now });
        let live = &mut self.scenery.live;
        live.falls.extend(falls);
        live.flights.extend(flights);
        live.grows.extend(grows);
        live.trim();
    }

    /// The changes on screen, over the towers.
    pub(super) fn paint_live(&self, vcx: &ViewRead<'_>, pt: &mut Painter, c: &SkyColors, now: f64) {
        let live = &self.scenery.live;
        let f = self.frame;
        for &Grow { item: r, start } in &live.grows {
            let Some(pos) = vcx.core.content().resolve(r).and_then(|item| self.pos_of(vcx, item)) else { continue };
            let Some(i) = self.sky.column_of(pos) else { continue };
            let st = self.stand(i, 1.0);
            let Reach { lo: v0, hi: v1 } = self.span(pos, st);
            if v0 >= st.hidden_from() {
                continue;
            }
            let Reach { lo: a, hi: b } = self.lane_of(i);
            let (middle, w) = ((a + b) / 2.0, b - a);
            let e = (now - start) as f32;
            let k = 1.0 - (1.0 - (e / tm::LIVE_GROW).clamp(0.0, 1.0)).powi(3);
            let front = v0 + (v1 - v0) * k;
            if k < 1.0 {
                // The part not grown yet is still sky.
                pt.rect(f.rect(a, b, front, v1), 0.0, self.sky_color(c, middle, (front + v1) / 2.0));
            }
            let s = (e / tm::LIVE_SPARK).clamp(0.0, 1.0);
            if s < 1.0 {
                let at = f.point(middle, front);
                let a = 1.0 - s;
                pt.circle_filled(at, 3.0 + w * 0.3 * s, faded(c.flash, 0.25 * a));
                pt.circle_filled(at, 1.5 + 1.5 * a, faded(c.flash, 0.95 * a));
                let ray = 4.0 + 8.0 * s;
                pt.polyline(&[at - v2(ray, 0.0), at + v2(ray, 0.0)], 1.0, faded(c.flash, 0.7 * a));
                pt.polyline(&[at - v2(0.0, ray), at + v2(0.0, ray)], 1.0, faded(c.flash, 0.7 * a));
            }
        }
        for fall in &live.falls {
            paint_fall(pt, &f, self, fall, now);
        }
        for flight in &live.flights {
            self.paint_flight(vcx, pt, &f, c, flight, now);
        }
    }

    /// A segment flying into its folder along an arc into the sky, with a pulse where it lands.
    #[allow(
        clippy::too_many_arguments,
        reason = "a paint helper gets each value it draws with; a struct for one call site would add nothing"
    )]
    fn paint_flight(&self, vcx: &ViewRead<'_>, pt: &mut Painter, f: &Frame, c: &SkyColors, fl: &Flight, now: f64) {
        let Some(u) = lane_u(&self.sky, fl.time) else { return };
        let from = (u + fl.u, fl.v);
        let to = vcx
            .core
            .content()
            .resolve(fl.folder)
            .and_then(|folder| self.pos_of(vcx, folder))
            .and_then(|pos| self.segment_rect(pos))
            .map(|r| f.uv(r.center()))
            .unwrap_or(from);
        let k = ((now - fl.start) as f32 / tm::LIVE_FLIGHT).clamp(0.0, 1.0);
        // Flies during the first four fifths, then pulses at the folder.
        let m = (k / 0.8).min(1.0);
        let m = m * m * (3.0 - 2.0 * m);
        let lift = 30.0 + 0.3 * (to.0 - from.0).abs();
        let ctrl = ((from.0 + to.0) / 2.0, from.1.max(to.1) + lift);
        let at = |t: f32| -> V2 {
            let (a, b) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t));
            f.point(a * from.0 + b * ctrl.0 + t * t * to.0, a * from.1 + b * ctrl.1 + t * t * to.1)
        };
        if m < 1.0 {
            let tail: Vec<V2> = (0..8).map(|j| at((m - 0.03 * j as f32).max(0.0))).collect();
            pt.polyline(&tail, 4.0, faded(fl.color, 0.25));
            pt.polyline(&tail, 1.5, faded(c.flash, 0.8));
            let head = at(m);
            pt.circle_filled(head, 6.0, faded(c.flash, 0.25));
            pt.circle_filled(head, 2.5, c.flash);
        } else {
            let p = (k - 0.8) / 0.2;
            let center = f.point(to.0, to.1);
            pt.circle_stroke(center, 4.0 + 14.0 * p, 1.5, faded(c.flash, 0.8 * (1.0 - p)));
        }
    }
}

/// A deleted segment's pieces falling to the ground, drifting a little and fading.
fn paint_fall(pt: &mut Painter, f: &Frame, tl: &super::Timeline, fall: &Fall, now: f64) {
    let Some(u) = lane_u(&tl.sky, fall.time) else { return };
    let k = ((now - fall.start) as f32 / tm::LIVE_CRUMBLE).clamp(0.0, 1.0);
    let (u, w) = (u + fall.lane.lo, fall.lane.hi - fall.lane.lo);
    let Reach { lo: v0, hi: v1 } = fall.v;
    let (cols, max_rows) = tm::LIVE_PIECES;
    let rows = (((v1 - v0) / 4.0).ceil() as u32).clamp(1, max_rows);
    let (pw, ph) = (w / cols as f32, (v1 - v0) / rows as f32);
    let alpha = 1.0 - k * k;
    for row in 0..rows {
        for col in 0..cols {
            let n = row * cols + col;
            let speed = 0.7 + 0.6 * noise(fall.seed, n);
            let base = v0 + ph * row as f32;
            let v = (base - (base + ph) * (k * speed).min(1.0).powi(2)).max(0.0);
            let drift = (noise(fall.seed, n + 97) - 0.5) * w * 0.9 * k;
            let a = u + pw * col as f32 + drift;
            let shrink = 0.5 * k * pw.min(ph);
            let r = f.rect(a + shrink / 2.0, a + pw - shrink / 2.0, v, v + (ph - shrink).max(0.5));
            pt.rect(r, 0.0, faded(fall.color, alpha));
        }
    }
}
