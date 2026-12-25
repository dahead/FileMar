//! Scrolling of the list: the offset (clamped to the content), the mouse wheel, bringing an item into view, and
//! thin overlay scroll bars that can be dragged or clicked.

use filemar_fs::listing::ItemIx;
use filemar_ui_base::axis::Axis;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::Painter;
use filemar_ui_base::theme::{Palette, mix};

/// Thickness of a scroll bar (the thumb is drawn a little thinner until hovered).
pub const BAR: f32 = 10.0;
/// Shortest thumb.
const MIN_THUMB: f32 = 24.0;

#[derive(Default)]
pub struct ScrollState {
    /// Scrolled distance of the content (positive = content moved up / left).
    pub offset: V2,
    /// Set the offset in the next paint (new folder: top; cached folder: where it was).
    pub reset_to: Option<V2>,
    /// Set the offset once the folder is read (a background tab read again).
    pub after_load: Option<V2>,
    /// Bring the item into view in the next paint.
    pub to_item: Option<ItemIx>,
    /// Content and viewport size of the last paint.
    content: V2,
    viewport: V2,
    drag: Option<ThumbDrag>,
    /// Bars of the last paint (window coordinates).
    bars: Bars,
}

/// A scroll bar's thumb held by the pointer.
#[derive(Clone, Copy)]
struct ThumbDrag {
    axis: Axis,
    /// The pointer's coordinate along the axis when the drag started.
    from: f32,
    /// The offset along the axis when the drag started.
    start: f32,
}

/// The scroll bars of the last paint, one per axis (`None`: no bar, the content fits).
#[derive(Default)]
struct Bars {
    horizontal: Option<Rect>,
    vertical: Option<Rect>,
}

impl Bars {
    fn get(&self, axis: Axis) -> Option<Rect> {
        match axis {
            Axis::Horizontal => self.horizontal,
            Axis::Vertical => self.vertical,
        }
    }

    fn set(&mut self, axis: Axis, bar: Option<Rect>) {
        match axis {
            Axis::Horizontal => self.horizontal = bar,
            Axis::Vertical => self.vertical = bar,
        }
    }
}

impl ScrollState {
    pub fn max(&self) -> V2 {
        v2((self.content.x - self.viewport.x).max(0.0), (self.content.y - self.viewport.y).max(0.0))
    }

    /// Sets the sizes for this paint and keeps the offset inside the content.
    pub fn update(&mut self, content: V2, viewport: V2) {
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
    pub fn by(&mut self, delta: V2) -> bool {
        let before = self.offset;
        self.offset = self.offset - delta;
        self.clamp();
        self.offset != before
    }

    /// Scrolls the least needed to show `r` (content coordinates) inside the viewport, which starts `top` below
    /// the content's top edge (the sticky header).
    pub fn show(&mut self, r: Rect, top: f32) {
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

    pub fn viewport(&self) -> V2 {
        self.viewport
    }

    /// Whether `p` lies on a scroll bar.
    pub fn on_bar(&self, p: V2) -> bool {
        Axis::BOTH.iter().filter_map(|&a| self.bars.get(a)).any(|b| b.contains(p))
    }

    /// Paints the scroll bars along the right and bottom edge of `area` (window coordinates).
    pub fn paint(&mut self, painter: &mut Painter, area: Rect, pointer: V2, p: &Palette) {
        let max = self.max();
        self.bars = Bars::default();
        for axis in Axis::BOTH {
            let (len, content, offset, limit) =
                (axis.len(area), axis.of(self.content), axis.of(self.offset), axis.of(max));
            if limit <= 0.0 || content <= 0.0 {
                continue;
            }
            let bar = match axis {
                Axis::Vertical => Rect::from_min_max(v2(area.right() - BAR, area.top()), area.max),
                Axis::Horizontal => {
                    Rect::from_min_max(v2(area.left(), area.bottom() - BAR), v2(area.right() - BAR, area.bottom()))
                }
            };
            self.bars.set(axis, Some(bar));
            let thumb_len = (len * len / content).clamp(MIN_THUMB.min(len), len);
            let pos = (len - thumb_len) * (offset / limit);
            let hot = bar.contains(pointer) || self.drag.is_some_and(|d| d.axis == axis);
            let inset = if hot { 2.0 } else { 3.0 };
            let thumb = match axis {
                Axis::Vertical => {
                    Rect::from_min_size(v2(bar.left() + inset, area.top() + pos), v2(BAR - 2.0 * inset, thumb_len))
                }
                Axis::Horizontal => {
                    Rect::from_min_size(v2(area.left() + pos, bar.top() + inset), v2(thumb_len, BAR - 2.0 * inset))
                }
            };
            let alpha = if hot { 0.45 } else { 0.28 };
            let radius = p.look.sizes().scroll_thumb.radius.min((BAR - 2.0 * inset) / 2.0);
            painter.rect(thumb, radius, mix(p.content, p.text, alpha));
        }
    }

    /// Primary press at `p`: on a bar, the thumb jumps there (if missed) and follows the pointer.
    pub fn press(&mut self, p: V2) -> bool {
        for axis in Axis::BOTH {
            let Some(bar) = self.bars.get(axis).filter(|b| b.contains(p)) else { continue };
            let (len, content, at, start) = (axis.len(bar), axis.of(self.content), axis.of(p), axis.start(bar));
            let limit = axis.of(self.max());
            let thumb_len = (len * len / content).clamp(MIN_THUMB.min(len), len);
            let thumb_start = start + (len - thumb_len) * (axis.of(self.offset) / limit.max(1.0));
            if at < thumb_start || at > thumb_start + thumb_len {
                // A click beside the thumb centers it there.
                let target = ((at - start - thumb_len / 2.0) / (len - thumb_len).max(1.0)) * limit;
                self.set_axis(axis, target);
            }
            self.drag = Some(ThumbDrag { axis, from: at, start: axis.of(self.offset) });
            return true;
        }
        false
    }

    /// The pointer moved while a thumb is dragged.
    pub fn drag_to(&mut self, p: V2) -> bool {
        let Some(ThumbDrag { axis, from, start }) = self.drag else { return false };
        let (len, content, at) = (axis.of(self.viewport), axis.of(self.content), axis.of(p));
        let limit = axis.of(self.max());
        let thumb_len = (len * len / content.max(1.0)).clamp(MIN_THUMB.min(len), len);
        let per_px = limit / (len - thumb_len).max(1.0);
        self.set_axis(axis, start + (at - from) * per_px);
        true
    }

    pub fn release(&mut self) -> bool {
        self.drag.take().is_some()
    }

    fn set_axis(&mut self, axis: Axis, value: f32) {
        axis.set(&mut self.offset, value);
        self.clamp();
    }
}
