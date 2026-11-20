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
}
