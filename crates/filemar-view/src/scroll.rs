//! Scrolling of the list: the offset (clamped to the content), the mouse wheel, bringing an item into view, and
//! scroll bars that can be dragged or clicked: thin ones over the content, or with a channel and arrows, as the look
//! has them.

use filemar_fs::listing::ItemIx;
use filemar_ui_base::axis::Axis;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::scroll_bar::{BarEnd, ChannelBar};
use filemar_ui_base::text::Painter;
use filemar_ui_base::theme::look::ScrollForm;
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use std::time::{Duration, Instant};

/// Shortest thumb.
const MIN_THUMB: f32 = 24.0;
/// How long an arrow is held before it goes on scrolling, and how far it then scrolls in each frame.
const ARROW_DELAY: Duration = Duration::from_millis(300);
const ARROW_GLIDE: f32 = 8.0;

/// Width of the line a channel shares with what is around the list.
const SHARED: f32 = 1.0;

/// Thickness of a scroll bar.
pub fn breadth(p: &Palette) -> f32 {
    p.look.sizes().scroll.breadth()
}

/// `area` without the strips its look keeps free for the scroll bars: at the right, and below content that is
/// `content` wide and does not fit.
pub fn beside_bars(area: Rect, content: f32, p: &Palette) -> Rect {
    let reserved = p.look.sizes().scroll.reserved();
    let right = area.right() - reserved;
    let below = if area.left() + content > right { reserved } else { 0.0 };
    Rect::from_min_max(area.min, v2(right, area.bottom() - below))
}

/// Whether a bar is shown where nothing scrolls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdleBar {
    /// Its empty channel, in the looks that have one: the content keeps clear of it.
    Shown,
    Hidden,
}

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
    held: Option<Held>,
    /// Bars of the last paint (window coordinates).
    bars: Bars,
}

/// What the pointer holds of a scroll bar.
#[derive(Clone, Copy)]
enum Held {
    Thumb(ThumbDrag),
    Arrow { axis: Axis, end: BarEnd, since: Instant },
}

impl Held {
    fn axis(self) -> Axis {
        match self {
            Held::Thumb(ThumbDrag { axis, .. }) | Held::Arrow { axis, .. } => axis,
        }
    }

    /// The arrow held of the bar along `axis`.
    fn arrow(self, axis: Axis) -> Option<BarEnd> {
        match self {
            Held::Arrow { axis: held, end, .. } if held == axis => Some(end),
            Held::Arrow { .. } | Held::Thumb(_) => None,
        }
    }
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

/// A scroll bar of the last paint, in window coordinates.
#[derive(Clone, Copy)]
struct Bar {
    bounds: Rect,
    /// Length of the arrow at each end.
    arrow: f32,
}

impl Bar {
    /// The bar with its arrows as `form` has them.
    fn new(bounds: Rect, axis: Axis, form: ScrollForm) -> Bar {
        Bar { bounds, arrow: form.arrow_in(axis.len(bounds), MIN_THUMB) }
    }

    /// The part of the bar from `from` to `to` along `axis`, measured from its start.
    fn part(&self, axis: Axis, from: f32, to: f32) -> Rect {
        let mut part = self.bounds;
        axis.set(&mut part.min, axis.start(self.bounds) + from);
        axis.set(&mut part.max, axis.start(self.bounds) + to);
        part
    }

    /// Where the thumb runs.
    fn track(&self, axis: Axis) -> Rect {
        self.part(axis, self.arrow, axis.len(self.bounds) - self.arrow)
    }

    /// The end whose arrow is at `p`, a point on the bar.
    fn arrow_at(&self, axis: Axis, p: V2) -> Option<BarEnd> {
        let track = self.track(axis);
        match axis.of(p) {
            at if at < axis.start(track) => Some(BarEnd::Start),
            at if at >= axis.start(track) + axis.len(track) => Some(BarEnd::End),
            _ => None,
        }
    }
}

/// The thumb along one axis: its length, its start in the track, and how far the content scrolls.
#[derive(Clone, Copy)]
struct Thumb {
    length: f32,
    start: f32,
    limit: f32,
    /// Length of the track.
    run: f32,
}

impl Thumb {
    /// How far the content scrolls for each pixel of the thumb.
    fn per_pixel(&self) -> f32 {
        self.limit / (self.run - self.length).max(1.0)
    }
}

/// The scroll bars of the last paint, one per axis (`None`: no bar, the content fits).
#[derive(Default)]
struct Bars {
    horizontal: Option<Bar>,
    vertical: Option<Bar>,
}

impl Bars {
    fn get(&self, axis: Axis) -> Option<Bar> {
        match axis {
            Axis::Horizontal => self.horizontal,
            Axis::Vertical => self.vertical,
        }
    }

    fn set(&mut self, axis: Axis, bar: Option<Bar>) {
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
        Axis::BOTH.iter().filter_map(|&a| self.bars.get(a)).any(|b| b.bounds.contains(p))
    }

    /// The thumb of `bar` along `axis`; `None`: the content fits.
    fn thumb(&self, axis: Axis, bar: &Bar) -> Option<Thumb> {
        let (run, view) = (axis.len(bar.track(axis)), axis.len(bar.bounds));
        let (content, limit) = (axis.of(self.content), axis.of(self.max()));
        if limit <= 0.0 || content <= 0.0 {
            return None;
        }
        let length = (run * view / content).clamp(MIN_THUMB.min(run), run);
        Some(Thumb { length, start: (run - length) * (axis.of(self.offset) / limit), limit, run })
    }

    /// Paints the scroll bars along the right and bottom edge of `area` (window coordinates); `idle` says what the
    /// vertical one does while nothing scrolls.
    pub fn paint(&mut self, painter: &mut Painter, area: Rect, pointer: V2, idle: IdleBar, p: &Palette) {
        if self.glide() {
            painter.request_frame();
        }
        let form = p.look.sizes().scroll;
        let breadth = form.breadth();
        self.bars = Bars::default();
        for axis in Axis::BOTH {
            let bounds = match axis {
                Axis::Vertical => Rect::from_min_max(v2(area.right() - breadth, area.top()), area.max),
                Axis::Horizontal => Rect::from_min_max(
                    v2(area.left(), area.bottom() - breadth),
                    v2(area.right() - breadth, area.bottom()),
                ),
            };
            let bounds = match form {
                ScrollForm::Overlay(_) => bounds,
                // Its outer lines are those around the list.
                ScrollForm::Channel { .. } => bounds.shrink2(v2(-SHARED, -SHARED)).translate(match axis {
                    Axis::Vertical => v2(SHARED, 0.0),
                    Axis::Horizontal => v2(0.0, SHARED),
                }),
            };
            let bar = Bar::new(bounds, axis, form);
            let track = bar.track(axis);
            let thumb = self.thumb(axis, &bar);
            match form {
                ScrollForm::Overlay(look) => {
                    let Some(thumb) = thumb else { continue };
                    let hot = bounds.contains(pointer) || self.held.is_some_and(|held| held.axis() == axis);
                    let width = if hot { look.active_width } else { look.width }.min(breadth);
                    let inset = (breadth - width) / 2.0;
                    let mut at = bar.part(axis, thumb.start, thumb.start + thumb.length);
                    at = match axis {
                        Axis::Vertical => at.shrink2(v2(inset, 0.0)),
                        Axis::Horizontal => at.shrink2(v2(0.0, inset)),
                    };
                    let alpha = if hot { 0.45 } else { 0.28 };
                    painter.rect(at, look.radius.min(width / 2.0), mix(p.content, p.text, alpha));
                }
                ScrollForm::Channel { .. } => {
                    if thumb.is_none() && (axis == Axis::Horizontal || idle == IdleBar::Hidden) {
                        continue;
                    }
                    let length = axis.len(bounds);
                    let from = |thumb: Thumb| bar.arrow + thumb.start.round();
                    painter.channel_bar(
                        &ChannelBar {
                            axis,
                            start_arrow: bar.part(axis, 0.0, bar.arrow),
                            end_arrow: bar.part(axis, length - bar.arrow, length),
                            track,
                            thumb: thumb.map(|t| bar.part(axis, from(t), from(t) + t.length.round())),
                            held: self.held.and_then(|held| held.arrow(axis)),
                        },
                        p,
                    );
                }
            }
            self.bars.set(axis, Some(bar));
        }
    }

    /// Primary press at `p` on a bar: an arrow scrolls a line, and on while it is held; the thumb jumps there (if
    /// missed) and follows the pointer.
    pub fn press(&mut self, p: V2) -> bool {
        for axis in Axis::BOTH {
            let Some(bar) = self.bars.get(axis).filter(|b| b.bounds.contains(p)) else { continue };
            let track = bar.track(axis);
            let Some(thumb) = self.thumb(axis, &bar) else { return true };
            if let Some(end) = bar.arrow_at(axis, p) {
                self.held = Some(Held::Arrow { axis, end, since: Instant::now() });
                self.step(axis, end, m::LIST_ROW_HEIGHT);
                return true;
            }
            let (at, start) = (axis.of(p), axis.start(track));
            let thumb_start = start + thumb.start;
            if at < thumb_start || at > thumb_start + thumb.length {
                // A click beside the thumb centers it there.
                self.set_axis(axis, (at - start - thumb.length / 2.0) * thumb.per_pixel());
            }
            self.held = Some(Held::Thumb(ThumbDrag { axis, from: at, start: axis.of(self.offset) }));
            return true;
        }
        false
    }

    /// The pointer moved while a part of a bar is held.
    pub fn drag_to(&mut self, p: V2) -> bool {
        match self.held {
            Some(Held::Thumb(ThumbDrag { axis, from, start })) => {
                if let Some(thumb) = self.bars.get(axis).and_then(|bar| self.thumb(axis, &bar)) {
                    self.set_axis(axis, start + (axis.of(p) - from) * thumb.per_pixel());
                }
                true
            }
            Some(Held::Arrow { .. }) => true,
            None => false,
        }
    }

    /// Scrolls on while an arrow is held; returns whether one is.
    fn glide(&mut self) -> bool {
        let Some(Held::Arrow { axis, end, since }) = self.held else { return false };
        if since.elapsed() >= ARROW_DELAY {
            self.step(axis, end, ARROW_GLIDE);
        }
        true
    }

    pub fn release(&mut self) -> bool {
        self.held.take().is_some()
    }

    /// Scrolls by `distance` towards `end`.
    fn step(&mut self, axis: Axis, end: BarEnd, distance: f32) {
        let by = match end {
            BarEnd::Start => -distance,
            BarEnd::End => distance,
        };
        self.set_axis(axis, axis.of(self.offset) + by);
    }

    fn set_axis(&mut self, axis: Axis, value: f32) {
        axis.set(&mut self.offset, value);
        self.clamp();
    }
}
