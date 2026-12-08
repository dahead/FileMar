//! Where the map lies on screen: world coordinates (the layout's depth and breadth turned per orientation) shown
//! from `pan` (the world point at the area's top left corner) at `zoom`. The camera knows neither the map nor the
//! view: each move gets the map's area on screen and the map's extent in world coordinates ([`super::geo`]).

use crate::theme as tm;
use filemar_core::zoom::ZoomStep;
use filemar_ui_base::axis::Orientation;
use filemar_ui_base::geom::{Rect, V2, v2};
use gpui::{ScrollDelta, ScrollWheelEvent};

/// GPUI reports a wheel notch as 3 lines.
const LINES_PER_NOTCH: f32 = 3.0;
/// Touchpad travel (pixels) that zooms as much as one wheel notch.
const PIXELS_PER_NOTCH: f32 = 50.0;

/// The camera, whether it is set for the map built last (a new map is fitted to the view), and the station "YOU"
/// was last scrolled into view for.
#[derive(Clone, Copy)]
pub(super) struct Camera {
    pub(super) pan: V2,
    pub(super) zoom: f32,
    pub(super) placed: bool,
    pub(super) shown_here: Option<crate::model::StationId>,
}

impl Default for Camera {
    fn default() -> Self {
        Camera { pan: v2(0.0, 0.0), zoom: 1.0, placed: false, shown_here: None }
    }
}

impl Camera {
    /// Screen point of world point `w` in the map's `area`.
    pub(super) fn screen(&self, area: Rect, w: V2) -> V2 {
        area.min + (w - self.pan) * self.zoom
    }

    /// World point of screen point `p` in the map's `area`.
    pub(super) fn world_of(&self, area: Rect, p: V2) -> V2 {
        self.pan + (p - area.min) * (1.0 / self.zoom)
    }

    /// Fits a new map (`bounds`: its extent) to `area`: as large as fits (between the zoom limits), its top station
    /// at the top (left to right: at the left), across centered where the map fits, else on the top station.
    pub(super) fn fit(&mut self, area: Rect, b: Rect, orientation: Orientation) {
        let room = area.size() - v2(2.0 * tm::MARGIN, 2.0 * tm::MARGIN);
        let zoom = (room.x / b.width().max(1.0)).min(room.y / b.height().max(1.0)).clamp(tm::ZOOM_FIT_MIN, 1.0);
        self.zoom = zoom;
        let view = area.size() * (1.0 / zoom);
        let margin = tm::MARGIN / zoom;
        let center = |lo: f32, hi: f32, view: f32| if hi - lo <= view { (lo + hi - view) / 2.0 } else { -view / 2.0 };
        self.pan = match orientation {
            Orientation::Vertical => v2(center(b.left(), b.right(), view.x), b.top() - margin),
            Orientation::Horizontal => v2(b.left() - margin, center(b.top(), b.bottom(), view.y)),
        };
    }

    /// Keeps some of the map (`bounds`) in view.
    pub(super) fn clamp_pan(&mut self, area: Rect, b: Rect) {
        let view = area.size() * (1.0 / self.zoom);
        let keep = tm::MARGIN * 2.0 / self.zoom;
        let pan = &mut self.pan;
        pan.x = pan.x.clamp(b.left() - view.x + keep, (b.right() - keep).max(b.left() - view.x + keep));
        pan.y = pan.y.clamp(b.top() - view.y + keep, (b.bottom() - keep).max(b.top() - view.y + keep));
    }

    /// Zooms by `factor` around screen point `at`.
    pub(super) fn zoom_at(&mut self, area: Rect, bounds: Rect, factor: f32, at: V2) {
        let before = self.world_of(area, at);
        self.zoom = (self.zoom * factor).clamp(tm::ZOOM_MIN, tm::ZOOM_MAX);
        self.pan = before - (at - area.min) * (1.0 / self.zoom);
        self.clamp_pan(area, bounds);
    }

    /// One zoom step around the middle of the view (Ctrl+Plus, Ctrl+Minus).
    pub(super) fn zoom_step(&mut self, area: Rect, bounds: Rect, step: ZoomStep) {
        let factor = match step {
            ZoomStep::In => tm::ZOOM_STEP,
            ZoomStep::Out => 1.0 / tm::ZOOM_STEP,
        };
        self.zoom_at(area, bounds, factor, area.center());
    }

    /// Moves the map by `d` on screen (a drag or the wheel).
    pub(super) fn pan_by(&mut self, area: Rect, bounds: Rect, d: V2) {
        self.pan = self.pan - d * (1.0 / self.zoom);
        self.clamp_pan(area, bounds);
    }

    /// Scrolls world point `w` (a station at its new place) to the middle of the view when it is not in view.
    pub(super) fn reveal(&mut self, area: Rect, bounds: Rect, w: V2) {
        if !area.shrink2(v2(tm::MARGIN, tm::MARGIN)).contains(self.screen(area, w)) {
            self.pan = w - area.size() * (0.5 / self.zoom);
            self.clamp_pan(area, bounds);
        }
    }

    /// The wheel over the map: it scrolls (Shift: sideways), with Ctrl it zooms around the pointer; returns whether
    /// the map moved.
    pub(super) fn wheel(&mut self, area: Rect, bounds: Rect, e: &ScrollWheelEvent) -> bool {
        let p = V2::from_point(e.position);
        let (wx, wy) = match e.delta {
            ScrollDelta::Lines(d) => (d.x * tm::WHEEL_STEP / LINES_PER_NOTCH, d.y * tm::WHEEL_STEP / LINES_PER_NOTCH),
            ScrollDelta::Pixels(d) => (f32::from(d.x), f32::from(d.y)),
        };
        if e.modifiers.control || e.modifiers.platform {
            let notches = match e.delta {
                ScrollDelta::Lines(d) => d.y / LINES_PER_NOTCH,
                ScrollDelta::Pixels(d) => f32::from(d.y) / PIXELS_PER_NOTCH,
            };
            if notches != 0.0 {
                self.zoom_at(area, bounds, tm::ZOOM_STEP.powf(notches), p);
            }
            return notches != 0.0;
        }
        let delta = if e.modifiers.shift && wx == 0.0 { v2(wy, 0.0) } else { v2(wx, wy) };
        self.pan_by(area, bounds, delta);
        true
    }
}
