//! The view's area on screen, how far its content is scrolled, and the pieces the last frame drew (hit-tested
//! from the top: the last drawn first).

use filemar_ui_base::geom::{Rect, V2};

pub struct HitMap<H> {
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
    pub fn area(&self) -> Rect {
        self.area
    }

    pub fn set_area(&mut self, area: Rect) {
        self.area = area;
    }

    pub fn contains(&self, p: V2) -> bool {
        self.area.contains(p)
    }

    pub fn scroll(&self) -> f32 {
        self.scroll
    }

    pub fn set_scroll(&mut self, scroll: f32) {
        self.scroll = scroll;
    }

    pub fn scroll_by(&mut self, d: f32) {
        self.scroll += d;
    }

    /// Keeps the scroll within `0..=max`.
    pub fn clamp_scroll(&mut self, max: f32) {
        self.scroll = self.scroll.clamp(0.0, max.max(0.0));
    }

    pub fn hits(&self) -> &[H] {
        &self.hits
    }

    /// The last frame's pieces, taken to be refilled for the next one ([`HitMap::put_hits`]) without allocating.
    pub fn take_hits(&mut self) -> Vec<H> {
        std::mem::take(&mut self.hits)
    }

    pub fn put_hits(&mut self, hits: Vec<H>) {
        self.hits = hits;
    }

    /// Adds a piece drawn in this frame.
    pub fn push(&mut self, hit: H) {
        self.hits.push(hit);
    }

    /// Forgets the last frame's pieces (keeping their room).
    pub fn clear_hits(&mut self) {
        self.hits.clear();
    }
}
