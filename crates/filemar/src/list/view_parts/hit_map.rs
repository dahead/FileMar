//! The view's area on screen, how far its content is scrolled, and the pieces the last frame drew (hit-tested
//! from the top: the last drawn first).

use crate::list::geom::{Rect, V2};

pub(in crate::list) struct HitMap<H> {
    area: Rect,
    scroll: f32,
    hits: Vec<H>,
}

impl<H> Default for HitMap<H> {
    fn default() -> Self {
        Self { area: Rect::default(), scroll: 0.0, hits: Vec::new() }
    }
}

impl<H> HitMap<H> {
    pub(in crate::list) fn area(&self) -> Rect {
        self.area
    }

    pub(in crate::list) fn set_area(&mut self, area: Rect) {
        self.area = area;
    }

    pub(in crate::list) fn contains(&self, p: V2) -> bool {
        self.area.contains(p)
    }

    pub(in crate::list) fn scroll(&self) -> f32 {
        self.scroll
    }

    pub(in crate::list) fn set_scroll(&mut self, scroll: f32) {
        self.scroll = scroll;
    }

    pub(in crate::list) fn scroll_by(&mut self, d: f32) {
        self.scroll += d;
    }

    /// Keeps the scroll within `0..=max`.
    pub(in crate::list) fn clamp_scroll(&mut self, max: f32) {
        self.scroll = self.scroll.clamp(0.0, max.max(0.0));
    }

    pub(in crate::list) fn hits(&self) -> &[H] {
        &self.hits
    }

    /// The last frame's pieces, taken to be refilled for the next one ([`HitMap::put_hits`]) without allocating.
    pub(in crate::list) fn take_hits(&mut self) -> Vec<H> {
        std::mem::take(&mut self.hits)
    }

    pub(in crate::list) fn put_hits(&mut self, hits: Vec<H>) {
        self.hits = hits;
    }

    /// Adds a piece drawn in this frame.
    pub(in crate::list) fn push(&mut self, hit: H) {
        self.hits.push(hit);
    }

    /// Forgets the last frame's pieces (keeping their room).
    pub(in crate::list) fn clear_hits(&mut self) {
        self.hits.clear();
    }
}
