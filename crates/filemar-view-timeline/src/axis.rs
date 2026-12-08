//! The axis of the timeline: a label under (or, vertical, beside) each tower where there is room, the coarser
//! unit's labels in a second row whose first label stays at the edge until the next one pushes it away, two small
//! dots where empty units are skipped, and the range being dragged. A click on a
//! label selects every item of its time range.

use super::Hit;
use super::Timeline;
use super::frame::Reach;
use crate::AxisLabel;
use crate::model::{self, AxisTime, LabelRow, Stretch, UnitSpan, When};
use crate::theme::{self as tm, SkyColors};
use filemar_ui_base::axis::Orientation;
use filemar_ui_base::geom::{Rect, v2};
use filemar_ui_base::text::{Painter, Size, faded};

impl Timeline {
    pub(super) fn paint_axis(&mut self, pt: &mut Painter, c: &SkyColors, buf: &mut String) {
        let mut labels = std::mem::take(&mut self.axis.labels);
        labels.clear();
        let f = self.frame;
        if self.sky.is_empty() {
            self.axis.labels = labels;
            return;
        }
        let format = filemar_ui_base::format::date_format();
        let (body, small) = (pt.line_height(Size::Body), pt.line_height(Size::Small));
        let Reach { lo: u0, hi: u1 } = f.lane_range();
        let w = self.bar();
        let unit = self.scale.unit;
        let visible = self.sky.visible(u0 - w, u1 + w);
        let hovered = |stretch: Stretch| self.hover.hovered() == Some(Hit::Label(stretch));
        // The unit's labels, each centered on its tower where it does not touch the one before.
        let mut last_end = f32::MIN;
        for i in visible {
            let tower = self.sky[i];
            let along = f.zero + tower.u + w / 2.0;
            if tower.after_jump
                && let Some(prev) = i.prev()
            {
                let gap_mid = f.zero + (self.sky[prev].u + w + tower.u) / 2.0;
                for d in [-2.0, 2.0] {
                    pt.circle_filled(f.point(gap_mid + d - f.zero, 0.0), 1.0, faded(c.axis, 0.7));
                }
            }
            let stretch = tower.stretch(unit);
            match tower.when {
                When::NoDate => {
                    buf.clear();
                    buf.push_str(filemar_i18n::t("timeline.no_date"));
                }
                When::At(start) => model::unit_label(start, unit, LabelRow::Minor, &format, buf),
            }
            let color = if hovered(stretch) { c.accent } else { c.label };
            let line = pt.shape(buf, Size::Small, color);
            let lw = f32::from(line.width());
            let (lo, hi, hot) = if f.orientation == Orientation::Vertical {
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
            if f.orientation == Orientation::Vertical {
                pt.line(&line, hot.right() - 3.0 - lw, along, Size::Small);
            } else {
                pt.line(&line, along - lw / 2.0, hot.center().y, Size::Small);
            }
            labels.push(AxisLabel { rect: hot, stretch });
        }
        // The coarser unit: one label per group of towers, kept at the view's edge while its group is in view.
        if let Some(coarse) = unit.coarser() {
            let mut groups: Vec<(AxisTime, f32, f32)> = Vec::new();
            for i in visible {
                let tower = self.sky[i];
                // The tower of the items without a date stands in no group.
                let Some(start) = tower.when.time() else { continue };
                let g = model::floor_to_unit(start, coarse);
                let (a, b) = (f.zero + tower.u, f.zero + tower.u + w);
                match groups.last_mut() {
                    Some(last) if last.0 == g => last.2 = b,
                    _ => groups.push((g, a, b)),
                }
            }
            for (k, &(g, a, b)) in groups.iter().enumerate() {
                let stretch = Stretch::Unit(UnitSpan { start: g, unit: coarse });
                model::unit_label(g, coarse, LabelRow::Major, &format, buf);
                let color = if hovered(stretch) { c.accent } else { c.label_major };
                let line = pt.shape(buf, Size::Body, color);
                let lw = f32::from(line.width());
                let next = groups.get(k + 1).map_or(f32::MAX, |n| n.1);
                if k > 0 {
                    // The boundary between two groups: a taller tick on the axis.
                    let tick = f.rect(a - 4.0 - f.zero, a - 3.0 - f.zero, -6.0, 6.0);
                    pt.rect(tick, 0.0, faded(c.axis, 0.6));
                }
                let hot = if f.orientation == Orientation::Vertical {
                    let y = (a + body / 2.0).max(f.start() + body / 2.0 + 6.0).min(next - body / 2.0 - 4.0).max(a);
                    let x = f.area.left() + tm::MARGIN;
                    pt.line(&line, x, y, Size::Body);
                    Rect::from_min_max(v2(x - 3.0, y - body / 2.0), v2(x + lw + 3.0, y + body / 2.0))
                } else {
                    let y = f.axis + tm::LABEL_OFFSET + small + 4.0 + body / 2.0;
                    let x = a.max(f.start() + 8.0).min(next - lw - tm::LABEL_GAP).max(a.min(b - lw));
                    pt.line(&line, x, y, Size::Body);
                    Rect::from_min_max(v2(x - 3.0, y - body / 2.0), v2(x + lw + 3.0, y + body / 2.0))
                };
                labels.push(AxisLabel { rect: hot, stretch });
            }
        }
        self.axis.labels = labels;
    }

    /// The range being dragged along the axis.
    pub(super) fn paint_range(&self, pt: &mut Painter, c: &SkyColors) {
        let Some(Reach { lo, hi }) = self.input.range.map(|range| range.reach()) else { return };
        let f = self.frame;
        pt.rect(f.rect(lo, hi, 0.0, f.sky), 0.0, faded(c.accent, 0.12));
        pt.rect(f.rect(lo, lo + 1.0, 0.0, f.sky), 0.0, c.accent);
        pt.rect(f.rect(hi - 1.0, hi, 0.0, f.sky), 0.0, c.accent);
    }
}
