//! The camera glide of the timeline: bringing a column into view farther away than [`tm::GLIDE_FAR`] of the view
//! (Home / End, Page Up / Page Down, a label whose range starts out of view) glides there with the time travel's
//! light streaks, weaker, instead of jumping; a short way stays a jump, and with reduced motion every way does
//! (and the streaks are left out). The wheel, the scroll bar, a zoom and a new folder or unit stop a glide where it
//! is.

use super::Timeline;
use super::frame::Reach;
use crate::model::SkyPos;
use crate::theme as tm;
use filemar_core::step::Step;
use filemar_view::view_cx::ViewMut;

/// A glide of the scroll offset along the axis.
#[derive(Clone, Copy)]
pub(super) struct Glide {
    from: f32,
    to: f32,
    start: f64,
    duration: f32,
}

impl Timeline {
    /// Brings the column of the segment at `pos` into view with the least scroll (as far as the skyline reaches),
    /// gliding where the way is long. Returns whether a glide started (another frame is needed).
    pub(super) fn show_segment(&mut self, vcx: &mut ViewMut<'_>, pos: SkyPos) -> bool {
        let Some(i) = self.sky.column_of(pos) else { return false };
        let Reach { lo, hi } = self.lane_of(i);
        let view = self.frame.length() - 2.0 * tm::LANE_PAD;
        // Where the view goes: a glide under way counts with its end.
        let offset = self.motion.glide.map_or_else(|| self.offset(&vcx.read()), |g| g.to);
        let to = if lo < offset {
            lo
        } else if hi > offset + view {
            // A column wider than the view shows its start.
            (hi - view).min(lo)
        } else {
            return false;
        };
        let max = self.frame.lane().of(vcx.core.viewport().scroll().max());
        let to = to.clamp(0.0, max.max(0.0));
        let from = self.offset(&vcx.read());
        let motion = self.prefs.motion;
        let duration = motion.duration(tm::GLIDE);
        if (to - from).abs() <= self.frame.length() * tm::GLIDE_FAR || duration <= 0.0 {
            self.motion.glide = None;
            self.set_offset(vcx, to);
            return false;
        }
        let now = filemar_ui_base::anim::now();
        self.motion.glide = Some(Glide { from, to, start: now, duration });
        if !motion.transitions_off() {
            let toward = if to < from { Step::Previous } else { Step::Next };
            self.scenery.fx.rush(toward, tm::GLIDE_STREAKS, now);
        }
        true
    }

    /// Moves a glide on (before the frame is placed). Returns whether it goes on (another frame is needed).
    pub(super) fn glide_step(&mut self, vcx: &mut ViewMut<'_>) -> bool {
        let Some(g) = self.motion.glide else { return false };
        let t = (((filemar_ui_base::anim::now() - g.start) as f32) / g.duration).clamp(0.0, 1.0);
        let k = 1.0 - (1.0 - t).powi(3);
        self.set_offset(vcx, g.from + (g.to - g.from) * k);
        if t >= 1.0 {
            self.motion.glide = None;
        }
        t < 1.0
    }

    /// Stops a glide where it is (the user scrolls or zooms, another folder or unit comes in).
    pub(super) fn stop_glide(&mut self) {
        self.motion.glide = None;
    }
}
