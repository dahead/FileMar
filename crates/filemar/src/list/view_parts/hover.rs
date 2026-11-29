//! What lies under the pointer, and the tooltip's piece on screen with what it shows.

use crate::list::geom::Rect;

pub(in crate::list) struct Hover<S, T = S> {
    hovered: Option<S>,
    tip: Option<(Rect, T)>,
}

impl<S, T> Default for Hover<S, T> {
    fn default() -> Self {
        Self { hovered: None, tip: None }
    }
}

impl<S: Copy + PartialEq, T: Copy> Hover<S, T> {
    pub(in crate::list) fn hovered(&self) -> Option<S> {
        self.hovered
    }

    pub(in crate::list) fn is_hovered(&self, spot: S) -> bool {
        self.hovered == Some(spot)
    }

    pub(in crate::list) fn tip(&self) -> Option<(Rect, T)> {
        self.tip
    }

    /// What the last paint found under the pointer, and the tooltip it shows.
    pub(in crate::list) fn set(&mut self, hovered: Option<S>, tip: Option<(Rect, T)>) {
        (self.hovered, self.tip) = (hovered, tip);
    }

    pub(in crate::list) fn clear(&mut self) {
        (self.hovered, self.tip) = (None, None);
    }
}
