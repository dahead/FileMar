//! The axis of the timeline: a label under (or, vertical, beside) each tower where there is room, the coarser
//! unit's labels in a second row whose first label stays at the edge until the next one pushes it away, two small
//! dots where empty units are skipped; the unit switch at the top left and the range being dragged. A click on a
//! label selects every item of its time range.

use super::super::FileList;
use super::super::geom::{Rect, V2, v2};
use super::super::text::{Align, Painter, Size, faded};
use super::Hit;
use crate::theme::mix;
use crate::theme::timeline::{self as tm, SkyColors};
use filemar_core::i18n::t;
use filemar_core::timeline::calendar;

impl FileList {
    pub(super) fn paint_axis(&mut self, pt: &mut Painter, c: &SkyColors, buf: &mut String) {
        let mut labels = std::mem::take(&mut self.timeline.labels);
        labels.clear();
        let tl = &self.timeline;
        let f = tl.frame;
        if tl.sky.is_empty() {
            self.timeline.labels = labels;
            return;
        }
        let format = filemar_core::datetime::current();
        let (body, small) = (pt.line_height(Size::Body), pt.line_height(Size::Small));
        let (u0, u1) = f.lane_range();
        let w = tl.bar();
        let unit = tl.unit;
        let visible = tl.sky.visible(u0 - w, u1 + w);
        let hovered = |from: i64| matches!(tl.hovered, Some(Hit::Label(a, _)) if a == from);
        // The unit's labels, each centered on its tower where it does not touch the one before.
        let mut last_end = f32::MIN;
        for i in visible.clone() {
            let tower = tl.sky.towers[i];
            let along = f.zero + tower.u + w / 2.0;
            if tower.after_jump && i > 0 {
                let gap_mid = f.zero + (tl.sky.towers[i - 1].u + w + tower.u) / 2.0;
                for d in [-2.0, 2.0] {
                    pt.circle_filled(f.point(gap_mid + d - f.zero, 0.0), 1.0, faded(c.axis, 0.7));
                }
            }
            calendar::label(tower.start, unit, false, &format, buf);
            let color = if hovered(tower.start) { c.accent } else { c.label };
            let line = pt.shape(buf, Size::Small, color);
            let lw = f32::from(line.width());
            let (lo, hi, hot) = if f.vertical {
                let x = f.axis - tm::LABEL_OFFSET;
                let hot = Rect::from_min_max(v2(x - lw - 3.0, along - small / 2.0), v2(x + 3.0, along + small / 2.0));
                (along - small / 2.0, along + small / 2.0, hot)
            } else {
                let y = f.axis + tm::LABEL_OFFSET + small / 2.0;
                let hot = Rect::from_min_max(
                    v2(along - lw / 2.0 - 3.0, y - small / 2.0),
                    v2(along + lw / 2.0 + 3.0, y + small / 2.0),
                );
                (along - lw / 2.0, along + lw / 2.0, hot)
            };
            if lo < last_end + tm::LABEL_GAP {
                continue;
            }
            last_end = hi;
            if f.vertical {
                pt.line(&line, hot.right() - 3.0 - lw, along, Size::Small);
            } else {
                pt.line(&line, along - lw / 2.0, hot.center().y, Size::Small);
            }
            labels.push((hot, tower.start, calendar::next(tower.start, unit)));
        }
        // The coarser unit: one label per group of towers, kept at the view's edge while its group is in view.
        if let Some(coarse) = unit.coarser() {
            let mut groups: Vec<(i64, f32, f32)> = Vec::new();
            for i in visible {
                let tower = tl.sky.towers[i];
                let g = calendar::floor(tower.start, coarse);
                let (a, b) = (f.zero + tower.u, f.zero + tower.u + w);
                match groups.last_mut() {
                    Some(last) if last.0 == g => last.2 = b,
                    _ => groups.push((g, a, b)),
                }
            }
            for (k, &(g, a, b)) in groups.iter().enumerate() {
                calendar::label(g, coarse, true, &format, buf);
                let color = if hovered(g) { c.accent } else { c.label_major };
                let line = pt.shape(buf, Size::Body, color);
                let lw = f32::from(line.width());
                let next = groups.get(k + 1).map_or(f32::MAX, |n| n.1);
                if k > 0 {
                    // The boundary between two groups: a taller tick on the axis.
                    let tick = f.rect(a - 4.0 - f.zero, a - 3.0 - f.zero, -6.0, 6.0);
                    pt.rect(tick, 0.0, faded(c.axis, 0.6));
                }
                let hot = if f.vertical {
                    let y = (a + body / 2.0).max(f.start() + body / 2.0 + 6.0).min(next - body / 2.0 - 4.0).max(a);
                    let x = f.area.left() + tm::SWITCH_MARGIN;
                    pt.line(&line, x, y, Size::Body);
                    Rect::from_min_max(v2(x - 3.0, y - body / 2.0), v2(x + lw + 3.0, y + body / 2.0))
                } else {
                    let y = f.axis + tm::LABEL_OFFSET + small + 4.0 + body / 2.0;
                    let x = a.max(f.start() + 8.0).min(next - lw - tm::LABEL_GAP).max(a.min(b - lw));
                    pt.line(&line, x, y, Size::Body);
                    Rect::from_min_max(v2(x - 3.0, y - body / 2.0), v2(x + lw + 3.0, y + body / 2.0))
                };
                labels.push((hot, g, calendar::next(g, coarse)));
            }
        }
        self.timeline.labels = labels;
    }

    /// The range being dragged along the axis.
    pub(super) fn paint_range(&self, pt: &mut Painter, c: &SkyColors) {
        let tl = &self.timeline;
        let Some((a, b)) = tl.input.range else { return };
        let f = tl.frame;
        let (lo, hi) = (a.min(b), a.max(b));
        pt.rect(f.rect(lo, hi, 0.0, f.sky), 0.0, faded(c.accent, 0.12));
        pt.rect(f.rect(lo, lo + 1.0, 0.0, f.sky), 0.0, c.accent);
        pt.rect(f.rect(hi - 1.0, hi, 0.0, f.sky), 0.0, c.accent);
    }

    /// The unit switch at the top left: one segment per fitting unit, the shown one highlighted.
    pub(super) fn paint_switch(&mut self, pt: &mut Painter, pointer: V2) {
        let mut segments = std::mem::take(&mut self.timeline.switch);
        segments.clear();
        let tl = &self.timeline;
        if tl.sky.is_empty() {
            self.timeline.switch = segments;
            return;
        }
        let p = self.palette;
        let origin = tl.frame.area.min + v2(tm::SWITCH_MARGIN, tm::SWITCH_MARGIN);
        let mut x = origin.x;
        for &unit in &tl.fitting {
            let line = pt.shape(t(unit.label()), Size::Body, p.text);
            let w = f32::from(line.width()) + 2.0 * tm::SWITCH_PAD;
            segments.push((Rect::from_min_size(v2(x, origin.y), v2(w, tm::SWITCH_HEIGHT)), unit));
            x += w;
        }
        let whole = Rect::from_min_max(origin, v2(x, origin.y + tm::SWITCH_HEIGHT));
        let radius = crate::theme::metrics::RADIUS_CONTROL as f32;
        pt.rect(whole, radius, faded(p.popup, 0.72));
        pt.stroke(whole, radius, 1.0, faded(p.text, 0.14));
        for &(r, unit) in &segments {
            let shown = unit == tl.unit;
            let inner = r.shrink2(v2(2.0, 2.0));
            if shown {
                pt.rect(inner, radius, mix(p.popup, p.accent, 0.3));
            } else if r.contains(pointer) {
                pt.rect(inner, radius, faded(p.text, 0.08));
            }
            let color = if shown { p.text } else { p.text_secondary };
            pt.text(r.center(), Align::Center, t(unit.label()), Size::Body, color);
        }
        self.timeline.switch = segments;
    }
}
