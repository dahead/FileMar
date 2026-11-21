//! Motion of the timeline: regroupings and scrolling. When clusters split or merge or columns part, every card
//! moves from where it was in the last frame to its new place — an item from its own old card, a new card from the
//! old card that held its time (children grow out of their cluster) — and old cards without a successor glide into
//! the card that now holds their time while they fade (merging into the parent). The wheel scrolls smoothly towards
//! a target, a drag released while moving goes on with decaying speed. Reduced motion jumps to the end.

use super::super::FileList;
use super::super::geom::Rect;
use super::{Key, Painted};
use crate::theme::timeline as tm;
use std::collections::{HashMap, HashSet};

/// A regrouping under way: the cards as they were shown when it started.
#[derive(Default)]
pub(super) struct Regroup {
    from: Vec<Painted>,
    items: HashMap<u32, Rect>,
    clusters: HashMap<Key, Rect>,
    start: f64,
    duration: f32,
}

/// Linear interpolation of two rectangles.
pub(super) fn lerp(a: Rect, b: Rect, k: f32) -> Rect {
    Rect::from_min_max(a.min + (b.min - a.min) * k, a.max + (b.max - a.max) * k)
}

impl Regroup {
    /// Starts moving from the cards `shown` in the last frame.
    pub fn start(&mut self, shown: &[Painted], now: f64, duration: f32) {
        self.from.clear();
        self.items.clear();
        self.clusters.clear();
        if duration <= 0.0 {
            return;
        }
        // A regrouping during another one starts from where the cards are now.
        self.from.extend(shown.iter().filter(|p| p.key.is_some()).copied());
        for p in &self.from {
            match p.key {
                Some(Key::Item(item)) => _ = self.items.insert(item, p.shown),
                Some(k) => _ = self.clusters.insert(k, p.shown),
                None => {}
            }
        }
        (self.start, self.duration) = (now, duration);
    }

    /// The eased progress (`None`: no regrouping under way).
    pub fn progress(&self, now: f64) -> Option<f32> {
        if self.from.is_empty() {
            return None;
        }
        let t = ((now - self.start) as f32 / self.duration).clamp(0.0, 1.0);
        (t < 1.0).then(|| 1.0 - (1.0 - t).powi(3))
    }

    pub fn clear_if_done(&mut self, now: f64) {
        if self.progress(now).is_none() {
            self.from.clear();
        }
    }

    /// Where a card that stands for `key` and starts at time `t0` comes from.
    pub fn origin(&self, key: Key, t0: i64) -> Option<Rect> {
        let own = match key {
            Key::Item(item) => self.items.get(&item),
            k => self.clusters.get(&k),
        };
        own.copied().or_else(|| self.holding(t0).map(|p| p.shown))
    }

    /// The old card whose time span holds `t`.
    fn holding(&self, t: i64) -> Option<&Painted> {
        self.from.iter().find(|p| p.t0 <= t && t <= p.t1)
    }

    /// The old cards that have no successor among `now` (keys of this frame): each with the rectangle of the new
    /// card holding its time, if any.
    pub fn vanished<'a>(&'a self, now: &'a [Painted]) -> impl Iterator<Item = (Rect, Option<Rect>)> + 'a {
        let keys: HashSet<Key> = now.iter().filter_map(|p| p.key).collect();
        self.from.iter().filter(move |p| p.key.is_some_and(|k| !keys.contains(&k))).map(move |p| {
            let to = now.iter().find(|n| n.key.is_some() && n.t0 <= p.t0 && p.t0 <= n.t1).map(|n| n.rect);
            (p.shown, to)
        })
    }
}

/// Smooth wheel scrolling and inertia.
#[derive(Default)]
pub(super) struct Scroll {
    /// The offset aimed at, where the move started and when.
    target: Option<(f32, f32, f64)>,
    /// Velocity after a drag (offset per second) and the time of the last step.
    fling: Option<(f32, f64)>,
}

impl Scroll {
    pub fn stop(&mut self) {
        (self.target, self.fling) = (None, None);
    }

    pub fn fling(&mut self, velocity: f32, now: f64) {
        self.target = None;
        self.fling = (velocity.abs() > tm::FLING_STOP).then_some((velocity, now));
    }
}

impl FileList {
    /// Scrolls the timeline by `delta` along the axis (positive: the offset grows), smoothly or at once.
    pub(super) fn timeline_scroll_by(&mut self, delta: f32, smooth: bool) {
        let off = self.timeline_offset();
        let max = if self.timeline.frame.vertical { self.scroll.max().y } else { self.scroll.max().x };
        let tl = &mut self.timeline;
        tl.motion = None;
        tl.scroll.fling = None;
        if !smooth {
            tl.scroll.target = None;
            return self.set_timeline_offset((off + delta).clamp(0.0, max));
        }
        let aim = tl.scroll.target.map_or(off, |t| t.1);
        tl.scroll.target = Some((off, (aim + delta).clamp(0.0, max), crate::anim::now()));
    }

    /// Moves a smooth scroll or a fling on; returns whether it goes on.
    pub(super) fn timeline_scroll_step(&mut self) -> bool {
        let now = crate::anim::now();
        if let Some((from, to, start)) = self.timeline.scroll.target {
            let t = ((now - start) as f32 / tm::SCROLL_DURATION).clamp(0.0, 1.0);
            let k = 1.0 - (1.0 - t).powi(3);
            self.set_timeline_offset(from + (to - from) * k);
            if t >= 1.0 {
                self.timeline.scroll.target = None;
            }
            return t < 1.0;
        }
        let Some((v, last)) = self.timeline.scroll.fling else { return false };
        let dt = ((now - last) as f32).min(0.05);
        let off = self.timeline_offset();
        self.set_timeline_offset(off + v * dt);
        let v = v * 0.5f32.powf(dt / tm::FLING_HALF_LIFE);
        let max = if self.timeline.frame.vertical { self.scroll.max().y } else { self.scroll.max().x };
        let at_end = (off <= 0.0 && v < 0.0) || (off >= max && v > 0.0);
        self.timeline.scroll.fling = (v.abs() > tm::FLING_STOP && !at_end).then_some((v, now));
        self.timeline.scroll.fling.is_some()
    }
}
