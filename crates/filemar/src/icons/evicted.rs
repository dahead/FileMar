//! Images evicted from the icon cache that windows may still hold in their sprite atlas. Every window has an atlas of
//! its own, so each window must drop each evicted image once; an image is let go when every window that paints file
//! lists has dropped it. A window that does not paint for a long time (minimized) must not keep them forever: beyond
//! [`MAX_HELD_BYTES`] the oldest go anyway, and such a window keeps their atlas space until it closes.

use gpui::RenderImage;
use std::collections::VecDeque;
use std::sync::Arc;

/// Bytes of pixels of evicted images held for windows that have not painted since.
const MAX_HELD_BYTES: usize = 16 << 20;

pub(super) struct Evicted<K> {
    /// Oldest first, with their bytes of pixels.
    images: VecDeque<(Arc<RenderImage>, usize)>,
    /// Sequence number of `images[0]`.
    base: u64,
    bytes: usize,
    /// Per window: the sequence number of the first image it has not dropped yet.
    windows: Vec<(K, u64)>,
}

impl<K: Copy + Eq> Evicted<K> {
    pub(super) fn new() -> Self {
        Self { images: VecDeque::new(), base: 0, bytes: 0, windows: Vec::new() }
    }

    pub(super) fn push(&mut self, image: Arc<RenderImage>, cost: usize) {
        self.images.push_back((image, cost));
        self.bytes += cost;
        while self.bytes > MAX_HELD_BYTES && self.images.len() > 1 {
            self.pop();
        }
    }

    /// `window` paints: it drops the images evicted since it last did (`drop`). Windows for which `alive` says no are
    /// forgotten; images every window has dropped are let go.
    pub(super) fn drop_in(&mut self, window: K, alive: impl Fn(K) -> bool, mut drop: impl FnMut(Arc<RenderImage>)) {
        let end = self.base + self.images.len() as u64;
        match self.windows.iter_mut().find(|(k, _)| *k == window) {
            Some((_, next)) => {
                for i in (*next).max(self.base)..end {
                    drop(self.images[(i - self.base) as usize].0.clone());
                }
                *next = end;
            }
            // A window painting for the first time has none of the earlier images in its atlas.
            None => self.windows.push((window, end)),
        }
        if self.images.is_empty() {
            return;
        }
        self.windows.retain(|(k, _)| alive(*k));
        let done = self.windows.iter().map(|(_, next)| *next).min().unwrap_or(end);
        while self.base < done {
            self.pop();
        }
    }

    fn pop(&mut self) {
        if let Some((_, cost)) = self.images.pop_front() {
            self.bytes -= cost;
            self.base += 1;
        }
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.images.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(px: u32) -> Arc<RenderImage> {
        let image = filemar_platform::Image { width: px, height: px, rgba: vec![0; (px * px * 4) as usize] };
        super::super::worker::render_image(image).expect("image").0
    }

    #[test]
    fn every_window_drops_every_image_once() {
        let mut evicted = Evicted::new();
        let (mut a, mut b) = (0, 0);
        evicted.drop_in(1, |_| true, |_| a += 1);
        evicted.drop_in(2, |_| true, |_| b += 1);
        evicted.push(image(8), 256);
        evicted.push(image(8), 256);
        evicted.drop_in(1, |_| true, |_| a += 1);
        assert_eq!((a, b, evicted.len()), (2, 0, 2), "kept for window 2");
        evicted.drop_in(2, |_| true, |_| b += 1);
        assert_eq!((a, b, evicted.len()), (2, 2, 0));
        evicted.drop_in(1, |_| true, |_| a += 1);
        assert_eq!(a, 2, "nothing dropped twice");
    }

    #[test]
    fn a_closed_window_holds_nothing() {
        let mut evicted = Evicted::new();
        evicted.drop_in(1, |_| true, |_| {});
        evicted.drop_in(2, |_| true, |_| {});
        evicted.push(image(8), 256);
        evicted.drop_in(1, |k| k == 1, |_| {});
        assert_eq!(evicted.len(), 0);
    }

    #[test]
    fn a_window_that_never_paints_holds_a_bounded_amount() {
        let mut evicted: Evicted<u32> = Evicted::new();
        evicted.drop_in(1, |_| true, |_| {});
        for _ in 0..100 {
            evicted.push(image(1), MAX_HELD_BYTES / 10);
        }
        assert!(evicted.bytes <= MAX_HELD_BYTES);
        let mut dropped = 0;
        evicted.drop_in(1, |_| true, |_| dropped += 1);
        assert_eq!((dropped, evicted.len()), (10, 0));
    }
}
