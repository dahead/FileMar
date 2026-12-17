//! Moving something into view: the [`RevealTarget`], its trip from the focused element out to the window (the
//! [`Reveal`] action, which every scroll area on the way handles and passes on), and the arithmetic of the smallest
//! scroll that shows it ([`scrolled_into_view`]).

use super::axes::ScrollAxes;
use gpui::{Along as _, App, Bounds, Pixels, Point, ScrollHandle, Window, px};
use std::sync::{Arc, Mutex, PoisonError};

/// Room kept between a target scrolled into view and the edge of the area around it.
const REVEAL_MARGIN: f32 = 8.0;

/// How far a clip may stick out of an area's view, from rounding, and still count as drawn inside it.
const CLIP_SLACK: Pixels = px(1.0);

/// The scroll offset (0 or below, as GPUI counts it) that shows a target `top` past the area's leading edge (at
/// the current `offset`) and `height` long in an area `view` long, along one axis: the smallest move, with a
/// margin; a target longer than the area shows its start.
pub fn scrolled_into_view(offset: f32, top: f32, height: f32, view: f32, max: f32) -> f32 {
    let margin = REVEAL_MARGIN.min((view - height).max(0.0) / 2.0);
    let moved = if top < margin || height > view {
        offset - top + margin
    } else if top + height > view - margin {
        offset - (top + height - view + margin)
    } else {
        offset
    };
    moved.clamp(-max.max(0.0), 0.0)
}

/// Something to move into view, in window coordinates: where it lies, and the clip it was drawn in, which tells
/// the scroll areas around it apart from those it only lies over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RevealTarget {
    bounds: Bounds<Pixels>,
    clip: Bounds<Pixels>,
}

impl RevealTarget {
    pub fn new(bounds: Bounds<Pixels>, clip: Bounds<Pixels>) -> Self {
        Self { bounds, clip }
    }

    /// An element being prepainted or painted at `bounds`, clipped by the window's content mask of that moment.
    pub fn drawn_at(bounds: Bounds<Pixels>, window: &Window) -> Self {
        Self::new(bounds, window.content_mask().bounds)
    }

    pub fn bounds(&self) -> Bounds<Pixels> {
        self.bounds
    }

    pub fn clip(&self) -> Bounds<Pixels> {
        self.clip
    }

    /// Sends the target from the focused element out to the window once this frame is drawn: every scroll area on
    /// the way moves it into view.
    pub fn reveal(self, window: &mut Window, cx: &mut App) {
        window.dispatch_action(Box::new(Reveal::new(self)), cx);
    }

    /// Moves the target into view in the area tracked by `handle`, which scrolls along `axes`, and returns what it
    /// hands on to the areas around it: the part it shows now, clipped by its view. The area stays where it is
    /// when the target was not drawn in it (it lies only over it) or the area has not been laid out yet.
    pub(crate) fn show_in(self, handle: &ScrollHandle, axes: ScrollAxes) -> RevealTarget {
        let view = handle.bounds();
        let before = handle.offset();
        // Everything the area scrolls through, in window coordinates.
        let content = Bounds::new(view.origin + before, view.size + handle.max_offset().into());
        if view.size.width <= px(0.) || view.size.height <= px(0.) || !self.lies_in(content) {
            return self;
        }
        let after = axes.axes().fold(before, |offset, axis| {
            let wanted = scrolled_into_view(
                f32::from(before.along(axis)),
                f32::from(self.bounds.origin.along(axis) - view.origin.along(axis)),
                f32::from(self.bounds.size.along(axis)),
                f32::from(view.size.along(axis)),
                f32::from(handle.max_offset().along(axis)),
            );
            offset.apply_along(axis, |_| px(wanted))
        });
        if after != before {
            handle.set_offset(after);
        }
        let moved = self.moved_by(after - before);
        RevealTarget::new(moved.bounds.intersect(&view), view)
    }

    /// Whether the target was drawn inside an area's `content`, so it scrolls with that area. Its clip lies there
    /// even while the target is scrolled out of the area's view (and an area around the target is, so its clip is
    /// empty); the clip of one drawn on a deferred layer over the area is the window's.
    fn lies_in(&self, content: Bounds<Pixels>) -> bool {
        self.clip.is_contained_within(&content.dilate(CLIP_SLACK))
    }

    fn moved_by(self, by: Point<Pixels>) -> Self {
        Self::new(
            Bounds::new(self.bounds.origin + by, self.bounds.size),
            self.clip,
        )
    }
}

/// A target on its way out to the window. Every scroll area it passes replaces it with what that area hands on,
/// so the next one sees the target as it lies after the inner ones scrolled. Shared, because GPUI hands every
/// listener the same action; behind a lock, because actions must be `Send`.
#[derive(Clone, gpui::Action)]
#[action(namespace = gpui_scroll_area, no_json, no_register)]
pub(crate) struct Reveal(Arc<Mutex<RevealTarget>>);

impl PartialEq for Reveal {
    /// The same trip, not an equal target.
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Reveal {
    fn new(target: RevealTarget) -> Self {
        Self(Arc::new(Mutex::new(target)))
    }

    /// The scroll area tracked by `handle` along `axes` moves the target into view and hands on what it shows.
    pub(crate) fn pass(&self, handle: &ScrollHandle, axes: ScrollAxes, window: &mut Window) {
        let mut target = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let before = handle.offset();
        *target = target.show_in(handle, axes);
        if handle.offset() != before {
            window.refresh();
        }
    }
}
