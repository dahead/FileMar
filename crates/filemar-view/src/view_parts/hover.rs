//! What lies under the pointer, and the tooltip's piece on screen with what it shows.

use filemar_ui_base::geom::Rect;

pub struct Hover<S, T = S> {
    hovered: Option<S>,
    tip: Option<(Rect, T)>,
}

impl<S, T> Default for Hover<S, T> {
    fn default() -> Self {
        Self { hovered: None, tip: None }
    }
}

impl<S: Copy + PartialEq, T: Copy> Hover<S, T> {
    pub fn hovered(&self) -> Option<S> {
        self.hovered
    }

    pub fn is_hovered(&self, spot: S) -> bool {
        self.hovered == Some(spot)
    }

    pub fn tip(&self) -> Option<(Rect, T)> {
        self.tip
    }

    /// What the last paint found under the pointer, and the tooltip it shows.
    pub fn set(&mut self, hovered: Option<S>, tip: Option<(Rect, T)>) {
        (self.hovered, self.tip) = (hovered, tip);
    }

    /// What lies under the pointer now; the tooltip stays until the next paint.
    pub fn set_hovered(&mut self, hovered: Option<S>) {
        self.hovered = hovered;
    }

    /// Nothing lies under the pointer any more; returns what did.
    pub fn take_hovered(&mut self) -> Option<S> {
        self.hovered.take()
    }

    pub fn clear(&mut self) {
        (self.hovered, self.tip) = (None, None);
    }
}
