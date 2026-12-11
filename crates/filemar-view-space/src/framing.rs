//! What the chart shows: the focus (the node of the tab's folder, shown whole), the glide from one focus to another,
//! the part of the root's size the icicle shows across (the focus's span, or less when zoomed along a row), and the
//! bars laid out for it in the last frame.

use crate::model::{Bar, Span, Spans};
use crate::theme as ts;
use filemar_fs::usage::UsageId;

/// What one frame shows: the window, the top row (a depth below the root, between two rows while gliding), and
/// whether a glide still runs.
#[derive(Clone, Copy)]
pub(super) struct Framed {
    pub(super) window: Span,
    pub(super) top: f32,
    pub(super) gliding: bool,
}

/// The glide from one focus to another: where the window and the top row were when it started, when that was, and
/// the node the rows are laid out from meanwhile (above both foci).
#[derive(Clone, Copy)]
struct Glide {
    from: Span,
    from_top: f32,
    start: f64,
    base: UsageId,
}

pub(super) struct Framing {
    focus: UsageId,
    glide: Option<Glide>,
    window: Span,
    bars: Vec<Bar>,
}

impl Default for Framing {
    fn default() -> Framing {
        Framing { focus: UsageId::ROOT, glide: None, window: Span::default(), bars: Vec::new() }
    }
}

impl Framing {
    pub(super) fn focus(&self) -> UsageId {
        self.focus
    }

    pub(super) fn window(&self) -> Span {
        self.window
    }

    /// The bars to lay out this frame in (refilled, keeping their room).
    pub(super) fn bars_mut(&mut self) -> &mut Vec<Bar> {
        &mut self.bars
    }

    pub(super) fn bars(&self) -> &[Bar] {
        &self.bars
    }

    /// What this frame shows; the focus's row is `to_top`.
    pub(super) fn current(&self, now: f64, duration: f32, to_top: f32) -> Framed {
        let still = Framed { window: self.window, top: to_top, gliding: false };
        let Some(g) = self.glide.filter(|_| duration > 0.0) else { return still };
        let t = ((now - g.start) as f32 / duration).clamp(0.0, 1.0);
        if t >= 1.0 {
            return still;
        }
        let e = 1.0 - (1.0 - t).powi(3);
        Framed {
            window: g.from.toward(self.window, f64::from(e)),
            top: g.from_top + (to_top - g.from_top) * e,
            gliding: true,
        }
    }

    /// The node the rows are laid out from in a frame that is `gliding` or not.
    pub(super) fn base(&self, gliding: bool) -> UsageId {
        self.glide.filter(|_| gliding).map_or(self.focus, |g| g.base)
    }

    /// Glides to `node` from what this frame shows (`from`), laying the rows out from `base` meanwhile; the window
    /// becomes `node`'s span.
    pub(super) fn glide_to(
        &mut self,
        node: UsageId,
        from: Framed,
        now: f64,
        duration: f32,
        base: UsageId,
        spans: &Spans,
    ) {
        self.glide = (duration > 0.0).then_some(Glide { from: from.window, from_top: from.top, start: now, base });
        self.focus = node;
        self.window = spans.window(node);
    }

    /// Shows `node` whole at once (a new tree, or the sunburst, which shows the focus's span).
    pub(super) fn jump(&mut self, node: UsageId, spans: &Spans) {
        self.focus = node;
        self.window = spans.window(node);
        self.glide = None;
    }

    /// The window is the focus's whole span (the sunburst, which does not zoom along its rings, and the icicle
    /// whose zoom is taken back; a glide goes on).
    pub(super) fn fit_window(&mut self, spans: &Spans) {
        self.window = spans.window(self.focus);
    }

    /// Whether the window is the focus's whole span.
    pub(super) fn fitted(&self, spans: &Spans) -> bool {
        self.window == spans.window(self.focus)
    }

    /// Another root or a tree that goes: the focus is the root, no glide.
    pub(super) fn reset(&mut self) {
        (self.focus, self.glide) = (UsageId::ROOT, None);
    }

    /// Shows `window`, kept inside the focus's span and `ts::ZOOM_MAX` times narrower at most.
    pub(super) fn clamp_window(&mut self, spans: &Spans, mut window: Span) {
        let whole = spans.window(self.focus);
        let min = whole.width() / ts::ZOOM_MAX;
        if window.width() > whole.width() {
            window = whole;
        }
        if window.width() < min {
            window = Span::around(window.mid(), min);
        }
        let shift = if window.start < whole.start {
            whole.start - window.start
        } else if window.end > whole.end {
            whole.end - window.end
        } else {
            0.0
        };
        self.window = window.shifted(shift);
    }

    /// Zooms along the rows by `factor` around the share `along` of the window's width.
    pub(super) fn zoom_at(&mut self, spans: &Spans, factor: f64, along: f64) {
        let width = self.window.width() / factor;
        let start = self.window.at(along) - width * along;
        self.glide = None;
        self.clamp_window(spans, Span { start, end: start + width });
    }
}
