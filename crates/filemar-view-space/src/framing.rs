//! What the chart shows: the focus (the node of the tab's folder, shown whole), the glide from one focus to another,
//! the part of the root's size the icicle shows across (the focus's span, or less when zoomed along a row), and the
//! bars laid out for it in the last frame.

use crate::model::{self, Bar, Spans};
use crate::theme as ts;
use filemar_fs::usage::UsageId;

/// The glide from one focus to another: where the window and the top row were when it started, and when.
#[derive(Clone, Copy)]
struct Glide {
    from: (f64, f64),
    from_top: f32,
    start: f64,
    /// The node the rows are laid out from while gliding (above both foci).
    base: UsageId,
    active: bool,
}

impl Default for Glide {
    fn default() -> Glide {
        Glide { from: (0.0, 0.0), from_top: 0.0, start: 0.0, base: UsageId::ROOT, active: false }
    }
}

pub(super) struct Framing {
    focus: UsageId,
    glide: Glide,
    window: (f64, f64),
    bars: Vec<Bar>,
}

impl Default for Framing {
    fn default() -> Framing {
        Framing { focus: UsageId::ROOT, glide: Glide::default(), window: (0.0, 0.0), bars: Vec::new() }
    }
}

impl Framing {
    pub(super) fn focus(&self) -> UsageId {
        self.focus
    }

    pub(super) fn window(&self) -> (f64, f64) {
        self.window
    }

    /// The bars to lay out this frame in (refilled, keeping their room).
    pub(super) fn bars_mut(&mut self) -> &mut Vec<Bar> {
        &mut self.bars
    }

    pub(super) fn bars(&self) -> &[Bar] {
        &self.bars
    }

    /// The window and the top row (a depth below the root, the focus's at `to_top`) in this frame, and whether a
    /// glide still runs.
    pub(super) fn current(&self, now: f64, duration: f32, to_top: f32) -> ((f64, f64), f32, bool) {
        let to = self.window;
        let g = &self.glide;
        if !g.active || duration <= 0.0 {
            return (to, to_top, false);
        }
        let t = ((now - g.start) as f32 / duration).clamp(0.0, 1.0);
        if t >= 1.0 {
            return (to, to_top, false);
        }
        let e = 1.0 - (1.0 - t).powi(3);
        let lerp = |a: f64, b: f64| a + (b - a) * f64::from(e);
        ((lerp(g.from.0, to.0), lerp(g.from.1, to.1)), g.from_top + (to_top - g.from_top) * e, true)
    }

    /// The node the rows are laid out from in this frame.
    pub(super) fn base(&self, gliding: bool) -> UsageId {
        if gliding { self.glide.base } else { self.focus }
    }

    /// Glides to `node` from the window `from` and top row `from_top` of this frame, laying the rows out from
    /// `base` meanwhile; the window becomes `node`'s span.
    pub(super) fn glide_to(
        &mut self,
        node: UsageId,
        from: ((f64, f64), f32),
        now: f64,
        duration: f32,
        base: UsageId,
        spans: &Spans,
    ) {
        self.glide = Glide { from: from.0, from_top: from.1, start: now, base, active: duration > 0.0 };
        self.focus = node;
        self.window = model::icicle_window_of(spans, node);
    }

    /// Shows `node` whole at once (a new tree, or the sunburst, which shows the focus's span).
    pub(super) fn jump(&mut self, node: UsageId, spans: &Spans) {
        self.focus = node;
        self.window = model::icicle_window_of(spans, node);
        self.glide.active = false;
    }

    /// The window is the focus's whole span (the sunburst, which does not zoom along its rings; a glide goes on).
    pub(super) fn fit_window(&mut self, spans: &Spans) {
        self.window = model::icicle_window_of(spans, self.focus);
    }

    /// Another root or a tree that goes: the focus is the root, no glide.
    pub(super) fn reset(&mut self) {
        (self.focus, self.glide.active) = (UsageId::ROOT, false);
    }

    /// Keeps the window inside the focus's span, `ts::ZOOM_MAX` times narrower at most.
    pub(super) fn clamp_window(&mut self, spans: &Spans, mut a: f64, mut b: f64) {
        let (fa, fb) = model::icicle_window_of(spans, self.focus);
        let min = (fb - fa) / ts::ZOOM_MAX;
        if b - a > fb - fa {
            (a, b) = (fa, fb);
        }
        if b - a < min {
            let mid = (a + b) / 2.0;
            (a, b) = (mid - min / 2.0, mid + min / 2.0);
        }
        let shift = if a < fa {
            fa - a
        } else if b > fb {
            fb - b
        } else {
            0.0
        };
        self.window = (a + shift, b + shift);
    }

    /// Zooms along the rows by `factor` around the share `along` of the window's width.
    pub(super) fn zoom_at(&mut self, spans: &Spans, factor: f64, along: f64) {
        let (a, b) = self.window;
        let t = a + (b - a) * along;
        let w = (b - a) / factor;
        self.glide.active = false;
        self.clamp_window(spans, t - w * along, t - w * along + w);
    }
}
