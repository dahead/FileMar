//! The timeline's zoom: the room the towers take, the unit that fits the items, and the wheel's and the zoom commands'
//! change of the pitch, which goes on to the next finer or coarser unit at the ends of the unit's pitches.

use super::Timeline;
use crate::model::{self, LanePoint, Pitch, Shape, TimeUnit};
use crate::theme as tm;
use filemar_core::zoom::ZoomStep;
use filemar_ui_base::geom::V2;
use filemar_view::view_cx::{ListRequest, ViewMut};

/// A change of the pitch (zoom): from and to, keeping the place `anchor` of the skyline at screen position `at` along
/// the axis.
#[derive(Clone, Copy)]
pub(super) struct Zoom {
    pub(super) from: Pitch,
    pub(super) to: Pitch,
    pub(super) start: f64,
    pub(super) duration: f32,
    pub(super) anchor: LanePoint,
    pub(super) at: f32,
}

impl Zoom {
    /// The pitch at time `now`, and whether the move is over.
    pub(super) fn at(&self, now: f64) -> (Pitch, bool) {
        let t = if self.duration <= 0.0 { 1.0 } else { (((now - self.start) as f32) / self.duration).clamp(0.0, 1.0) };
        let k = 1.0 - (1.0 - t).powi(3);
        (self.from.toward(self.to, k), t >= 1.0)
    }
}

impl Timeline {
    /// What `unit` makes of the items, where it fits them.
    fn shape(&self, unit: TimeUnit) -> Option<&Shape> {
        self.scale.shapes.iter().find(|s| s.0 == unit).map(|s| &s.1)
    }

    /// Room for the towers along the axis.
    pub(super) fn room(&self) -> f32 {
        (self.frame.length() - 2.0 * tm::LANE_PAD).max(1.0)
    }

    /// Room before the first tower: the padding, and half the room left where the skyline is shorter than the view
    /// (it stands in the middle).
    pub(super) fn lead(&self) -> f32 {
        tm::LANE_PAD + ((self.room() - self.sky.length()) / 2.0).max(0.0)
    }

    /// The pitch that spreads the towers of `unit` over the view.
    pub(super) fn fit_pitch(&self, unit: TimeUnit) -> Pitch {
        let over = |shape: &Shape| shape.pitch_over(self.room()).within(Pitch::LEAST, Pitch::SPREAD);
        self.shape(unit).map_or(Pitch::START, over)
    }

    /// The unit that tells the items apart best in stacks while its whole skyline fits the view at a readable
    /// pitch.
    pub(super) fn pick_automatic(&self) -> TimeUnit {
        let room = self.room();
        model::automatic(&self.scale.shapes, self.towers.sorted.len(), |s| s.pitch_over(room) >= Pitch::COMFORT)
    }

    /// The wheel and the zoom commands: the pitch grows (`factor` > 1) or shrinks around window point `p`; past the
    /// ends of the unit's pitches the next finer or coarser unit takes over.
    pub(super) fn zoom_at(&mut self, vcx: &mut ViewMut<'_>, factor: f32, p: V2) {
        let at = self.frame.along(p);
        let unit = self.scale.unit;
        let target = self.motion.zoom.map_or(self.scale.pitch, |z| z.to).times(factor);
        let next = if target > unit.widest() {
            unit.finer()
        } else if target < Pitch::LEAST {
            unit.coarser()
        } else {
            None
        };
        if let Some(next) = next.filter(|u| self.scale.fitting.contains(u)) {
            // The new unit starts with the skyline as long as the zoom would have made it.
            let pitch = match (self.shape(unit), self.shape(next)) {
                (Some(old), Some(new)) => new.pitch_over(old.length(target)),
                _ => Pitch::START,
            };
            self.scale.pending_anchor = self.when_at(p).map(|when| crate::Anchor { when, at });
            self.scale.pending_pitch = Some(pitch.within(Pitch::LEAST, next.widest()));
            return self.set_unit_at(vcx, next);
        }
        self.scale.fitted = false;
        self.stop_glide();
        let to = target.within(Pitch::LEAST, unit.widest());
        let anchor = self.sky.lane_point(at - self.frame.zero);
        let duration = self.prefs.motion.duration(tm::ZOOM_DURATION);
        let now = filemar_ui_base::anim::now();
        let from = self.motion.zoom.map_or(self.scale.pitch, |z| z.at(now).0);
        self.motion.zoom = Some(Zoom { from, to, start: now, duration, anchor, at });
        vcx.notify();
    }

    /// One zoom step around the middle of the view (Ctrl+Plus, Ctrl+Minus).
    pub(crate) fn zoom_step(&mut self, vcx: &mut ViewMut<'_>, step: ZoomStep) {
        let factor = match step {
            ZoomStep::In => tm::ZOOM_STEP,
            ZoomStep::Out => 1.0 / tm::ZOOM_STEP,
        };
        let middle = self.frame.area.center();
        self.zoom_at(vcx, factor, middle);
    }

    /// Whether the user zoomed: the towers no longer spread over the view by themselves.
    pub(crate) fn zoomed(&self) -> bool {
        !self.scale.fitted
    }

    /// Back to the zoom the view starts with: the towers of the shown unit spread over the view.
    pub(crate) fn zoom_reset(&mut self, vcx: &mut ViewMut<'_>) {
        self.stop_glide();
        self.motion.zoom = None;
        self.scale.fitted = true;
        vcx.notify();
    }

    pub(super) fn set_unit_at(&mut self, vcx: &mut ViewMut<'_>, unit: TimeUnit) {
        self.scale.unit_requested = unit != self.scale.unit;
        vcx.request(ListRequest::EditLook(Box::new(move |s| _ = super::LOOK.change(s, |l| l.unit = Some(unit)))));
        vcx.notify();
    }
}
