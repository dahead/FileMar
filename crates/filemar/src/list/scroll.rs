//! Scrolling of the list: the offset (clamped to the content), the mouse wheel, bringing an item into view, and
//! thin overlay scroll bars that can be dragged or clicked.

use super::FileList;
use super::geom::{Rect, V2, v2};
use super::text::Painter;
use crate::theme::{Palette, mix};
use filemar_fs::listing::ItemIx;

/// Thickness of a scroll bar (the thumb is drawn a little thinner until hovered).
pub(super) const BAR: f32 = 10.0;
/// Shortest thumb.
const MIN_THUMB: f32 = 24.0;

#[derive(Default)]
pub(super) struct ScrollState {
    /// Scrolled distance of the content (positive = content moved up / left).
    pub(crate) offset: V2,
    /// Set the offset in the next paint (new folder: top; cached folder: where it was).
    pub(crate) reset_to: Option<V2>,
    /// Set the offset once the folder is read (a background tab read again, `budget.rs`).
    pub(crate) after_load: Option<V2>,
    /// Bring the item into view in the next paint.
    pub(crate) to_item: Option<ItemIx>,
    /// Content and viewport size of the last paint.
    content: V2,
    viewport: V2,
    /// Thumb drag: (vertical, pointer coordinate at the start, offset at the start).
    drag: Option<(bool, f32, f32)>,
    /// Bars of the last paint (window coordinates): vertical, horizontal.
    bars: [Option<Rect>; 2],
}

impl ScrollState {
    pub(super) fn max(&self) -> V2 {
        v2((self.content.x - self.viewport.x).max(0.0), (self.content.y - self.viewport.y).max(0.0))
    }

    /// Sets the sizes for this paint and keeps the offset inside the content.
    pub(super) fn update(&mut self, content: V2, viewport: V2) {
        self.content = content;
        self.viewport = viewport;
        if let Some(to) = self.reset_to.take() {
            self.offset = to;
        }
        self.clamp();
    }

    fn clamp(&mut self) {
        let max = self.max();
        self.offset = v2(self.offset.x.clamp(0.0, max.x), self.offset.y.clamp(0.0, max.y));
    }

    /// Scrolls by `delta` (wheel: positive y = content moves down); returns whether the offset changed.
    pub(super) fn by(&mut self, delta: V2) -> bool {
        let before = self.offset;
        self.offset = self.offset - delta;
        self.clamp();
        self.offset != before
    }

    /// Scrolls the least needed to show `r` (content coordinates) inside the viewport, which starts `top` below
    /// the content's top edge (the sticky header).
    pub(super) fn show(&mut self, r: Rect, top: f32) {
        let (vx, vy) = (self.viewport.x, self.viewport.y - top);
        let y = r.top() - top;
        if y < self.offset.y {
            self.offset.y = y;
        } else if r.bottom() - top > self.offset.y + vy {
            self.offset.y = r.bottom() - top - vy;
        }
        if r.left() < self.offset.x {
            self.offset.x = r.left();
        } else if r.right() > self.offset.x + vx {
            self.offset.x = (r.right() - vx).min(r.left());
        }
        self.clamp();
    }

    pub(super) fn viewport(&self) -> V2 {
        self.viewport
    }

    /// Whether `p` lies on a scroll bar.
    pub(super) fn on_bar(&self, p: V2) -> bool {
        self.bars.iter().flatten().any(|b| b.contains(p))
    }

    /// Paints the scroll bars along the right and bottom edge of `area` (window coordinates).
    pub(super) fn paint(&mut self, painter: &mut Painter, area: Rect, pointer: V2, p: &Palette) {
        let max = self.max();
        self.bars = [None, None];
        for vertical in [true, false] {
            let (len, content, offset, limit) = if vertical {
                (area.height(), self.content.y, self.offset.y, max.y)
            } else {
                (area.width(), self.content.x, self.offset.x, max.x)
            };
            if limit <= 0.0 || content <= 0.0 {
                continue;
            }
            let bar = if vertical {
                Rect::from_min_max(v2(area.right() - BAR, area.top()), area.max)
            } else {
                Rect::from_min_max(v2(area.left(), area.bottom() - BAR), v2(area.right() - BAR, area.bottom()))
            };
            self.bars[!vertical as usize] = Some(bar);
            let thumb_len = (len * len / content).clamp(MIN_THUMB.min(len), len);
            let pos = (len - thumb_len) * (offset / limit);
            let hot = bar.contains(pointer) || self.drag.is_some_and(|(v, ..)| v == vertical);
            let inset = if hot { 2.0 } else { 3.0 };
            let thumb = if vertical {
                Rect::from_min_size(v2(bar.left() + inset, area.top() + pos), v2(BAR - 2.0 * inset, thumb_len))
            } else {
                Rect::from_min_size(v2(area.left() + pos, bar.top() + inset), v2(thumb_len, BAR - 2.0 * inset))
            };
            let alpha = if hot { 0.45 } else { 0.28 };
            painter.rect(thumb, (BAR - 2.0 * inset) / 2.0, mix(p.content, p.text, alpha));
        }
    }

    /// Primary press at `p`: on a bar, the thumb jumps there (if missed) and follows the pointer.
    pub(super) fn press(&mut self, p: V2) -> bool {
        for (i, bar) in self.bars.iter().enumerate() {
            let Some(bar) = bar else { continue };
            if !bar.contains(p) {
                continue;
            }
            let vertical = i == 0;
            let (len, content, at, start) = if vertical {
                (bar.height(), self.content.y, p.y, bar.top())
            } else {
                (bar.width(), self.content.x, p.x, bar.left())
            };
            let limit = if vertical { self.max().y } else { self.max().x };
            let thumb_len = (len * len / content).clamp(MIN_THUMB.min(len), len);
            let offset = if vertical { self.offset.y } else { self.offset.x };
            let thumb_start = start + (len - thumb_len) * (offset / limit.max(1.0));
            if at < thumb_start || at > thumb_start + thumb_len {
                // A click beside the thumb centers it there.
                let target = ((at - start - thumb_len / 2.0) / (len - thumb_len).max(1.0)) * limit;
                self.set_axis(vertical, target);
            }
            let offset = if vertical { self.offset.y } else { self.offset.x };
            self.drag = Some((vertical, at, offset));
            return true;
        }
        false
    }

    /// The pointer moved while a thumb is dragged.
    pub(super) fn drag_to(&mut self, p: V2) -> bool {
        let Some((vertical, from, start)) = self.drag else { return false };
        let (len, content, at) =
            if vertical { (self.viewport.y, self.content.y, p.y) } else { (self.viewport.x, self.content.x, p.x) };
        let limit = if vertical { self.max().y } else { self.max().x };
        let thumb_len = (len * len / content.max(1.0)).clamp(MIN_THUMB.min(len), len);
        let per_px = limit / (len - thumb_len).max(1.0);
        self.set_axis(vertical, start + (at - from) * per_px);
        true
    }

    pub(super) fn release(&mut self) -> bool {
        self.drag.take().is_some()
    }

    fn set_axis(&mut self, vertical: bool, value: f32) {
        if vertical {
            self.offset.y = value;
        } else {
            self.offset.x = value;
        }
        self.clamp();
    }
}

impl FileList {}
