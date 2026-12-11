//! The timeline's pitch (zoom): the room the towers take, the unit that fits the items, and the wheel's and the zoom
//! commands' change of the pitch, which goes on to the next finer or coarser unit at its ends.

use super::Timeline;
use crate::model::{self, Shape, TimeUnit};
use crate::theme as tm;
use filemar_core::zoom::ZoomStep;
use filemar_view::view_cx::{ListRequest, ViewMut};

/// A change of the pitch (zoom): from and to, keeping lane coordinate `anchor` (in pitches) at screen position
/// `at` along the axis.
#[derive(Clone, Copy)]
pub(super) struct Zoom {
    pub(super) from: f32,
    pub(super) to: f32,
    pub(super) start: f64,
    pub(super) duration: f32,
    pub(super) anchor: f32,
    pub(super) at: f32,
}

impl Zoom {
    /// The pitch at time `now`, and whether the move is over.
    pub(super) fn at(&self, now: f64) -> (f32, bool) {
        let t = if self.duration <= 0.0 { 1.0 } else { (((now - self.start) as f32) / self.duration).clamp(0.0, 1.0) };
        let k = 1.0 - (1.0 - t).powi(3);
        (self.from * (self.to / self.from).powf(k), t >= 1.0)
    }
}

/// Pitches a skyline of `shape` takes along the axis: one per tower, a little more per jump.
fn slots(shape: &Shape) -> f32 {
    (shape.towers as f32 + shape.jumps as f32 * tm::JUMP_SHARE).max(1.0)
}

impl Timeline {
    pub(super) fn slots(&self, unit: TimeUnit) -> Option<f32> {
        self.scale.shapes.iter().find(|s| s.0 == unit).map(|s| slots(&s.1))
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
    pub(super) fn fit_pitch(&self, unit: TimeUnit) -> f32 {
        self.slots(unit).map_or(tm::PITCH, |n| (self.room() / n).clamp(tm::PITCH_MIN, tm::PITCH_MAX))
    }

    /// The unit that tells the items apart best in stacks while its whole skyline fits the view at a readable
    /// pitch.
    pub(super) fn pick_automatic(&self) -> TimeUnit {
        let room = self.room();
        model::automatic(&self.scale.shapes, self.towers.sorted.len(), |s| room / slots(s) >= tm::PITCH_COMFORT)
    }

    /// The wheel and the zoom commands: the pitch grows (`factor` > 1) or shrinks around screen position `at`
    /// along the axis; past its ends the next finer or coarser unit takes over.
    pub(super) fn zoom_at(&mut self, vcx: &mut ViewMut<'_>, factor: f32, at: f32) {
        let target = self.motion.zoom.map_or(self.scale.pitch, |z| z.to) * factor;
        let next = if target > tm::PITCH_MAX {
            self.scale.unit.finer()
        } else if target < tm::PITCH_MIN {
            self.scale.unit.coarser()
        } else {
            None
        };
        if let Some(unit) = next.filter(|u| self.scale.fitting.contains(u)) {
            // The new unit starts with the skyline as long as the zoom would have made it.
            let pitch = match (self.slots(self.scale.unit), self.slots(unit)) {
                (Some(old), Some(new)) => target * old / new,
                _ => tm::PITCH,
            };
            self.scale.pending_anchor = self.when_at(at).map(|when| crate::Anchor { when, at });
            self.scale.pending_pitch = Some(pitch.clamp(tm::PITCH_MIN, tm::PITCH_MAX));
            return self.set_unit_at(vcx, unit);
        }
        self.scale.fitted = false;
        self.stop_glide();
        let to = target.clamp(tm::PITCH_MIN, tm::PITCH_MAX);
        let pitch = self.sky.pitch().max(1.0);
        let anchor = (at - self.frame.zero) / pitch;
        let duration = self.prefs.motion.duration(tm::ZOOM_DURATION);
        let from = self.motion.zoom.map_or(self.scale.pitch, |z| z.at(filemar_ui_base::anim::now()).0);
        self.motion.zoom = Some(Zoom { from, to, start: filemar_ui_base::anim::now(), duration, anchor, at });
        vcx.notify();
    }

    /// One zoom step around the middle of the view (Ctrl+Plus, Ctrl+Minus).
    pub(crate) fn zoom_step(&mut self, vcx: &mut ViewMut<'_>, step: ZoomStep) {
        let factor = match step {
            ZoomStep::In => tm::ZOOM_STEP,
            ZoomStep::Out => 1.0 / tm::ZOOM_STEP,
        };
        let f = self.frame;
        self.zoom_at(vcx, factor, (f.start() + f.end()) / 2.0);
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
