//! The overview strip along the timeline (below it, or right of a vertical one): the whole range as a density
//! histogram with the same gap compression as the view (the layout at the zoom where everything fits), "today", and
//! the window of what the view shows. Dragging the window pans, dragging one of its ends zooms around the other
//! end, a click elsewhere jumps there. The histogram is built once per order, size and strip length.

use super::super::FileList;
use super::super::geom::{Rect, V2, v2};
use super::super::text::{Painter, faded};
use super::{Anchor, Frame};
use crate::theme::mix;
use crate::theme::timeline as tm;
use filemar_core::timeline::layout::Params;
use gpui::Context;

/// What a press on the strip holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Grab {
    /// The window, this far (strip pixels) from its start.
    Window(f32),
    /// One end of the window, the other one staying at time `fixed`; zoom and window length at the press.
    End { fixed: i64, zoom: f64, length: f32, from: f32 },
}

#[derive(Default)]
pub(super) struct OverviewState {
    /// Items per bin of the strip, the fullest bin, and what they were made for (order, sizes, strip length).
    bins: Vec<u32>,
    max: u32,
    built: Option<(u64, Params, i32)>,
}

impl OverviewState {
    pub fn invalidate(&mut self) {
        self.built = None;
    }
}

/// The strip's length along the axis.
fn length(f: &Frame, strip: Rect) -> f32 {
    if f.vertical { strip.height() } else { strip.width() }
}

/// Distance of window point `p` along the strip from its oldest end.
fn along(f: &Frame, strip: Rect, p: V2) -> f32 {
    if f.vertical { strip.bottom() - p.y } else { p.x - strip.left() }
}

/// The window rectangle of the strip range `u0..u1`, `across` its full thickness.
fn rect(f: &Frame, strip: Rect, (u0, u1): (f32, f32)) -> Rect {
    if f.vertical {
        Rect::from_min_max(v2(strip.left(), strip.bottom() - u1), v2(strip.right(), strip.bottom() - u0))
    } else {
        Rect::from_min_max(v2(strip.left() + u0, strip.top()), v2(strip.left() + u1, strip.bottom()))
    }
}

impl FileList {
    /// Strip pixels per layout pixel of the fitting layout.
    fn overview_scale(&self, strip: Rect) -> f32 {
        let tl = &self.timeline;
        length(&tl.frame, strip) / tl.fit.length.max(1.0)
    }

    /// The range of the strip the view shows.
    fn overview_window(&self, strip: Rect) -> (f32, f32) {
        let tl = &self.timeline;
        let (f, off, len) = (tl.frame, tl.offset(&self.scroll), tl.layout.length);
        let (a, b) = (f.along_at(f.band.min, off, len), f.along_at(f.band.max, off, len));
        let (ta, tb) = (tl.layout.time_at(a.min(b)), tl.layout.time_at(a.max(b)));
        let k = self.overview_scale(strip);
        let (u0, u1) = (tl.fit.x_of(ta) * k, tl.fit.x_of(tb) * k);
        let mid = (u0 + u1) / 2.0;
        let half = ((u1 - u0) / 2.0).max(tm::OVERVIEW_GRIP);
        (mid - half, mid + half)
    }

    /// The time at strip distance `u`.
    fn overview_time(&self, strip: Rect, u: f32) -> i64 {
        self.timeline.fit.time_at(u / self.overview_scale(strip))
    }

    /// Builds the fitting layout and the histogram when the order, the sizes or the strip changed.
    pub(super) fn timeline_overview_prepare(&mut self) {
        let tl = &mut self.timeline;
        let (Some(strip), Some((_, params, generation))) = (tl.frame.overview, tl.laid) else { return };
        let n = length(&tl.frame, strip);
        let key = (generation, params, n.round() as i32);
        if tl.overview.built == Some(key) {
            return;
        }
        tl.overview.built = Some(key);
        tl.fit.build(&tl.groups, tl.limits.0, &params, Some(filemar_core::datetime::now()));
        let bins = (n / tm::OVERVIEW_BIN).ceil().max(1.0) as usize;
        let k = n / tl.fit.length.max(1.0);
        let ov = &mut tl.overview;
        ov.bins.clear();
        ov.bins.resize(bins, 0);
        for b in &tl.fit.blocks[tl.fit.dated_from..] {
            if b.count == 0 {
                continue;
            }
            let i0 = ((b.x0 * k / tm::OVERVIEW_BIN) as usize).min(bins - 1);
            let i1 = ((b.x1 * k / tm::OVERVIEW_BIN) as usize).clamp(i0, bins - 1);
            let share = b.count.div_ceil((i1 - i0 + 1) as u32);
            for bin in &mut ov.bins[i0..=i1] {
                *bin += share;
            }
        }
        ov.max = ov.bins.iter().copied().max().unwrap_or(0);
    }

    /// A left press at `p`: what it holds on the strip (`None`: not on the strip). A press beside the window jumps
    /// there and holds the window by its middle.
    pub(super) fn timeline_overview_press(&mut self, p: V2, cx: &mut Context<Self>) -> Option<Grab> {
        let tl = &self.timeline;
        let strip = tl.frame.overview.filter(|r| r.contains(p))?;
        tl.groups.span()?;
        let u = along(&tl.frame, strip, p);
        let (w0, w1) = self.overview_window(strip);
        let end = |fixed_u: f32, from: f32| {
            let fixed = self.overview_time(strip, fixed_u);
            let zoom = tl.motion.map_or(tl.zoom, |m| m.to);
            Grab::End { fixed, zoom, length: w1 - w0, from }
        };
        if (u - w0).abs() <= tm::OVERVIEW_GRIP {
            return Some(end(w1, w1));
        }
        if (u - w1).abs() <= tm::OVERVIEW_GRIP {
            return Some(end(w0, w0));
        }
        if u > w0 && u < w1 {
            return Some(Grab::Window(u - w0));
        }
        let t = self.overview_time(strip, u);
        self.timeline_center_on(t, cx);
        Some(Grab::Window((w1 - w0) / 2.0))
    }

    /// The pointer moved to `p` while holding `grab`.
    pub(super) fn timeline_overview_drag(&mut self, grab: Grab, p: V2, cx: &mut Context<Self>) {
        let tl = &self.timeline;
        let Some(strip) = tl.frame.overview else { return };
        let u = along(&tl.frame, strip, p).clamp(0.0, length(&tl.frame, strip));
        match grab {
            Grab::Window(d) => {
                let (w0, w1) = self.overview_window(strip);
                let t = self.overview_time(strip, u - d + (w1 - w0) / 2.0);
                let tl = &mut self.timeline;
                tl.motion = None;
                tl.scroll.stop();
                let (a, middle) = (tl.layout.x_of(t), tl.middle());
                self.timeline_place(a, middle);
            }
            Grab::End { fixed, zoom, length, from } => {
                let now = (u - from).abs().max(2.0 * tm::OVERVIEW_GRIP);
                let tl = &self.timeline;
                let s = tl.frame.screen_along(tl.layout.x_of(fixed), tl.offset(&self.scroll), tl.layout.length);
                self.timeline_zoom_to(zoom * f64::from(length / now), Anchor::Time(fixed), (s, s), 0.0, cx);
            }
        }
        cx.notify();
    }

    pub(super) fn timeline_paint_overview(&self, pt: &mut Painter) {
        let tl = &self.timeline;
        let Some(strip) = tl.frame.overview else { return };
        if tl.groups.span().is_none() {
            return;
        }
        let (f, p) = (&tl.frame, self.palette);
        let n = length(f, strip);
        pt.rect(strip, tm::OVERVIEW_RADIUS, mix(p.content, p.text, if p.dark { 0.05 } else { 0.03 }));
        let ov = &tl.overview;
        let across = if f.vertical { strip.width() } else { strip.height() } - 4.0;
        let bar = faded(p.text_secondary, 0.55);
        let max = (ov.max.max(1) as f32).sqrt();
        for (i, &count) in ov.bins.iter().enumerate() {
            if count == 0 {
                continue;
            }
            let h = (across * (count as f32).sqrt() / max).max(1.0);
            let u0 = i as f32 * tm::OVERVIEW_BIN;
            let u1 = (u0 + tm::OVERVIEW_BIN - 1.0).min(n);
            let r = if f.vertical {
                Rect::from_min_max(
                    v2(strip.left() + 2.0, strip.bottom() - u1),
                    v2(strip.left() + 2.0 + h, strip.bottom() - u0),
                )
            } else {
                Rect::from_min_max(
                    v2(strip.left() + u0, strip.bottom() - 2.0 - h),
                    v2(strip.left() + u1, strip.bottom() - 2.0),
                )
            };
            pt.rect(r, 0.0, bar);
        }
        let k = self.overview_scale(strip);
        let now = filemar_core::datetime::now();
        if tl.fit.blocks.last().is_some_and(|b| b.t1 >= now) {
            let u = tl.fit.x_of(now) * k;
            pt.rect(rect(f, strip, (u - 0.75, u + 0.75)), 0.0, faded(p.accent, 0.8));
        }
        let window = rect(f, strip, self.overview_window(strip));
        let hovered = strip.contains(self.pointer.pos);
        pt.rect(window, tm::OVERVIEW_RADIUS, faded(p.accent, if hovered { 0.2 } else { 0.12 }));
        pt.stroke(window, tm::OVERVIEW_RADIUS, 1.0, faded(p.accent, if hovered { 1.0 } else { 0.7 }));
    }
}
