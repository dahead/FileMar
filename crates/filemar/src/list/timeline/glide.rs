//! The camera glide of the timeline: bringing a tower into view farther away than [`tm::GLIDE_FAR`] of the view
//! (Home / End, Page Up / Page Down, a label whose range starts out of view) glides there with the time travel's
//! light streaks, weaker, instead of jumping; a short way stays a jump, and with reduced motion every way does
//! (and the streaks are left out). The wheel, the scroll bar, a zoom and a new folder or unit stop a glide where it
//! is.

use super::super::FileList;
use crate::shared::Shared;
use crate::theme::timeline as tm;

/// A glide of the scroll offset along the axis.
#[derive(Clone, Copy)]
pub(super) struct Glide {
    from: f32,
    to: f32,
    start: f64,
    duration: f32,
}

impl FileList {
    /// Brings tower `i` into view with the least scroll (as far as the skyline reaches), gliding where the way is
    /// long. Returns whether a glide started (another frame is needed).
    pub(super) fn timeline_show_tower(&mut self, i: usize, cx: &gpui::App) -> bool {
        let tl = &*self.views.timeline;
        let Some(tower) = tl.sky.towers.get(i) else { return false };
        let (u, bar) = (tower.u, tl.bar());
        let view = tl.frame.length() - 2.0 * tm::LANE_PAD;
        // Where the view goes: a glide under way counts with its end.
        let offset = tl.glide.map_or_else(|| self.timeline_offset(), |g| g.to);
        let to = if u < offset {
            u
        } else if u + bar > offset + view {
            u + bar - view
        } else {
            return false;
        };
        let max = if tl.frame.vertical { self.core.scroll.max().y } else { self.core.scroll.max().x };
        let to = to.clamp(0.0, max.max(0.0));
        let from = self.timeline_offset();
        let settings = &Shared::get(cx).settings;
        let duration = crate::anim::duration(tm::GLIDE, settings);
        if (to - from).abs() <= tl.frame.length() * tm::GLIDE_FAR || duration <= 0.0 {
            self.views.timeline.glide = None;
            self.set_timeline_offset(to);
            return false;
        }
        let now = crate::anim::now();
        self.views.timeline.glide = Some(Glide { from, to, start: now, duration });
        if !crate::anim::transitions_off(settings) {
            self.views.timeline.fx.rush(to - from, tm::GLIDE_STREAKS, now);
        }
        true
    }

    /// Moves a glide on (before the frame is placed). Returns whether it goes on (another frame is needed).
    pub(super) fn timeline_glide_step(&mut self) -> bool {
        let Some(g) = self.views.timeline.glide else { return false };
        let t = (((crate::anim::now() - g.start) as f32) / g.duration).clamp(0.0, 1.0);
        let k = 1.0 - (1.0 - t).powi(3);
        self.set_timeline_offset(g.from + (g.to - g.from) * k);
        if t >= 1.0 {
            self.views.timeline.glide = None;
        }
        t < 1.0
    }

    /// Stops a glide where it is (the user scrolls or zooms, another folder or unit comes in).
    pub(super) fn timeline_stop_glide(&mut self) {
        self.views.timeline.glide = None;
    }
}
