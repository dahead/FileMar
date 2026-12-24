//! An image preview: fitted into the area (centered, never scaled above its own pixels) until the user zooms. A click
//! toggles between fit and actual pixels, Ctrl+wheel zooms around the pointer, dragging or the wheel pans a zoomed
//! image.

use super::scroll::ScrollKey;
use filemar_fs::usage::Dimensions;
use gpui::{
    AnyElement, Bounds, Context, Corners, CursorStyle, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point, RenderImage, ScrollDelta,
    ScrollEvent, Size, Styled as _, canvas, div, point, px, size,
};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

/// Zoom limits (image pixels per device pixel) and the step of one wheel notch.
const MIN_ZOOM: f32 = 0.05;
const MAX_ZOOM: f32 = 16.0;
const STEP: f32 = 1.25;
/// How far one arrow key pans a zoomed image.
const PAN_STEP: f32 = 40.0;
/// A press that moved less than this is a click.
const CLICK_SLOP: f32 = 3.0;

/// Where the image is drawn: its size, the zoom and the pan offset.
#[derive(Clone, Copy)]
struct Geometry {
    /// Decoded size (px).
    size: Dimensions,
    /// `None`: fit into the area; else image pixels per device pixel.
    zoom: Option<f32>,
    /// Offset of the image's center from the area's center.
    offset: Point<Pixels>,
}

impl Geometry {
    /// Size in window pixels at device scale `scale` (one image pixel per device pixel).
    fn natural(&self, scale: f32) -> Size<Pixels> {
        size(px(self.size.width as f32 / scale), px(self.size.height as f32 / scale))
    }

    fn fit(&self, bounds: Bounds<Pixels>, scale: f32) -> f32 {
        let n = self.natural(scale);
        (bounds.size.width / n.width).min(bounds.size.height / n.height).min(1.0)
    }

    /// The rectangle the image is drawn in.
    fn shown(&self, bounds: Bounds<Pixels>, scale: f32) -> Bounds<Pixels> {
        let z = self.zoom.unwrap_or_else(|| self.fit(bounds, scale));
        let n = self.natural(scale);
        let s = size(n.width * z, n.height * z);
        let c = bounds.center() + self.offset;
        Bounds::new(point(c.x - s.width / 2.0, c.y - s.height / 2.0), s)
    }

    /// Keeps a zoomed image from leaving the area.
    fn clamp(&mut self, bounds: Bounds<Pixels>, scale: f32) {
        let s = self.shown(bounds, scale).size;
        let max_x = ((s.width - bounds.size.width) / 2.0).max(px(0.0));
        let max_y = ((s.height - bounds.size.height) / 2.0).max(px(0.0));
        self.offset = point(self.offset.x.clamp(-max_x, max_x), self.offset.y.clamp(-max_y, max_y));
    }
}

/// A press on the image that is still held.
#[derive(Clone, Copy)]
struct Press {
    /// Where the pointer went down.
    start: Point<Pixels>,
    /// The pan offset then.
    offset: Point<Pixels>,
    /// A click until the pointer moved far enough, then a drag that pans.
    gesture: Gesture,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Gesture {
    Click,
    Drag,
}

pub(crate) struct ImageView {
    image: Arc<RenderImage>,
    /// Decoded size (px).
    size: Dimensions,
    /// The file's own size when the preview was scaled down.
    original: Option<Dimensions>,
    geo: Geometry,
    /// The press of a click or drag.
    press: Option<Press>,
    /// Area and device scale of the last draw (for zooming around the pointer).
    last: Rc<Cell<(Bounds<Pixels>, f32)>>,
}

impl ImageView {
    pub(crate) fn new(image: Arc<RenderImage>, size: Dimensions, original: Option<Dimensions>) -> Self {
        let last = Rc::new(Cell::new((Bounds::default(), 1.0)));
        let geo = Geometry { size, zoom: None, offset: Point::default() };
        ImageView { image, size, original, geo, press: None, last }
    }

    /// Decoded size (px).
    pub(crate) fn size(&self) -> Dimensions {
        self.size
    }

    /// The file's own size when the preview was scaled down.
    pub(crate) fn original(&self) -> Option<Dimensions> {
        self.original
    }

    /// The image, given up (to be freed from the texture atlas).
    pub(crate) fn into_image(self) -> Arc<RenderImage> {
        self.image
    }

    fn clamp(&mut self) {
        let (bounds, scale) = self.last.get();
        self.geo.clamp(bounds, scale);
    }

    /// Zooms by `factor` keeping the image point under `at` in place.
    fn zoom_at(&mut self, factor: f32, at: Point<Pixels>) {
        let (bounds, scale) = self.last.get();
        let old = self.geo.zoom.unwrap_or_else(|| self.geo.fit(bounds, scale));
        let new = (old * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        let rel = at - bounds.center() - self.geo.offset;
        let k = new / old;
        self.geo.offset = self.geo.offset + rel - point(rel.x * k, rel.y * k);
        self.geo.zoom = Some(new);
        self.clamp();
    }

    /// Pans a zoomed image by `key`: a step, a page (the height shown), or to the top or bottom edge. Whether it
    /// moved: an image fitted into the area does not.
    pub(crate) fn scroll(&mut self, key: ScrollKey) -> bool {
        if self.geo.zoom.is_none() {
            return false;
        }
        let (bounds, _) = self.last.get();
        let (step, page) = (px(PAN_STEP), bounds.size.height);
        // The offset moves the image: showing more of its top moves it down.
        let far = bounds.size.height + self.shown_height();
        let delta = match key {
            ScrollKey::Up => point(px(0.0), step),
            ScrollKey::Down => point(px(0.0), -step),
            ScrollKey::Left => point(step, px(0.0)),
            ScrollKey::Right => point(-step, px(0.0)),
            ScrollKey::PageUp => point(px(0.0), page),
            ScrollKey::PageDown => point(px(0.0), -page),
            ScrollKey::Home => point(px(0.0), far),
            ScrollKey::End => point(px(0.0), -far),
        };
        let before = self.geo.offset;
        self.geo.offset += delta;
        self.clamp();
        self.geo.offset != before
    }

    /// The height of the image as drawn at the last draw.
    fn shown_height(&self) -> Pixels {
        let (bounds, scale) = self.last.get();
        self.geo.shown(bounds, scale).size.height
    }

    /// Click: fit ↔ actual pixels (around the pointer).
    fn toggle(&mut self, at: Point<Pixels>) {
        if self.geo.zoom.is_some() {
            self.geo.zoom = None;
            self.geo.offset = Point::default();
        } else {
            let (bounds, scale) = self.last.get();
            let fit = self.geo.fit(bounds, scale);
            self.geo.zoom = Some(fit);
            self.zoom_at(1.0 / fit, at);
        }
    }

    /// The image with its pointer handling; `image_of` finds this view in the owner `V`.
    pub(crate) fn element<V: 'static>(
        &self,
        image_of: fn(&mut V) -> Option<&mut ImageView>,
        cx: &mut Context<V>,
    ) -> AnyElement {
        let image = self.image.clone();
        let last = self.last.clone();
        let zoomed = self.geo.zoom.is_some();
        let geo = self.geo;
        div()
            .id("preview_image")
            .size_full()
            .overflow_hidden()
            .cursor(if zoomed { CursorStyle::OpenHand } else { CursorStyle::PointingHand })
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        let scale = window.scale_factor();
                        last.set((bounds, scale));
                        let shown = geo.shown(bounds, scale);
                        let _ = window.paint_image(bounds, shown, Corners::default(), image, 0, false);
                    },
                )
                .size_full(),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |owner, e: &MouseDownEvent, _, _| {
                    with_image(owner, image_of, |v| {
                        v.press = Some(Press { start: e.position, offset: v.geo.offset, gesture: Gesture::Click })
                    });
                }),
            )
            .on_mouse_move(cx.listener(move |owner, e: &MouseMoveEvent, _, cx| {
                let moved = with_image(owner, image_of, |v| {
                    // Released outside the preview (or the window): the press is over, nothing pans.
                    if e.pressed_button != Some(MouseButton::Left) {
                        v.press = None;
                        return false;
                    }
                    let Some(Press { start, offset, gesture }) = v.press else { return false };
                    let d = e.position - start;
                    if gesture == Gesture::Click && d.x.abs().max(d.y.abs()) < px(CLICK_SLOP) {
                        return false;
                    }
                    v.press = Some(Press { start, offset, gesture: Gesture::Drag });
                    if v.geo.zoom.is_some() {
                        v.geo.offset = offset + d;
                        v.clamp();
                    }
                    true
                });
                if moved == Some(true) {
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |owner, e: &MouseUpEvent, _, cx| {
                    with_image(owner, image_of, |v| {
                        if let Some(Press { gesture: Gesture::Click, .. }) = v.press.take() {
                            v.toggle(e.position);
                        }
                    });
                    cx.notify();
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(move |owner, _: &MouseUpEvent, _, _| {
                    with_image(owner, image_of, |v| v.press = None);
                }),
            )
            .on_scroll(cx.listener(move |owner, e: &ScrollEvent, _, cx| {
                let line = px(40.0);
                let delta = match e.delta {
                    ScrollDelta::Pixels(p) => p,
                    ScrollDelta::Lines(l) => point(line * l.x, line * l.y),
                };
                let zooms = e.modifiers.secondary(cx);
                let handled = with_image(owner, image_of, |v| {
                    if zooms {
                        v.zoom_at(if delta.y > px(0.0) { STEP } else { 1.0 / STEP }, e.position);
                        true
                    } else if v.geo.zoom.is_some() {
                        v.geo.offset += delta;
                        v.clamp();
                        true
                    } else {
                        false
                    }
                });
                if handled == Some(true) {
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .into_any_element()
    }
}

/// Runs `f` on the owner's image view, if it shows an image.
fn with_image<V, R>(
    owner: &mut V,
    image_of: fn(&mut V) -> Option<&mut ImageView>,
    f: impl FnOnce(&mut ImageView) -> R,
) -> Option<R> {
    image_of(owner).map(f)
}
