//! The camera glide of the timeline: bringing a tower into view farther away than [`tm::GLIDE_FAR`] of the view
//! (Home / End, Page Up / Page Down, a label whose range starts out of view) glides there with the time travel's
//! light streaks, weaker, instead of jumping; a short way stays a jump, and with reduced motion every way does
//! (and the streaks are left out). The wheel, the scroll bar, a zoom and a new folder or unit stop a glide where it
//! is.

use super::Timeline;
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
    /// Brings tower `i` into view with the least scroll (as far as the skyline reaches), gliding where the way is
    /// long. Returns whether a glide started (another frame is needed).
    pub(super) fn show_tower(&mut self, vcx: &mut ViewMut<'_>, i: usize, cx: &gpui::App) -> bool {
        let Some(tower) = self.sky.towers().get(i) else { return false };
        let (u, bar) = (tower.u, self.bar());
        let view = self.frame.length() - 2.0 * tm::LANE_PAD;
        // Where the view goes: a glide under way counts with its end.
        let offset = self.motion.glide.map_or_else(|| self.offset(&vcx.read()), |g| g.to);
        let to = if u < offset {
            u
        } else if u + bar > offset + view {
            u + bar - view
        } else {
            return false;
        };
        let max = if self.frame.vertical {
            vcx.core.viewport().scroll().max().y
        } else {
            vcx.core.viewport().scroll().max().x
        };
        let to = to.clamp(0.0, max.max(0.0));
        let from = self.offset(&vcx.read());
        let settings = &vcx.host().settings(cx);
        let duration = filemar_ui_base::anim::duration(tm::GLIDE, settings);
        if (to - from).abs() <= self.frame.length() * tm::GLIDE_FAR || duration <= 0.0 {
            self.motion.glide = None;
            self.set_offset(vcx, to);
            return false;
        }
        let now = filemar_ui_base::anim::now();
        self.motion.glide = Some(Glide { from, to, start: now, duration });
        if !filemar_ui_base::anim::transitions_off(settings) {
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
