//! The plaque on the ground of the timeline: hovering a tower or an axis label sums up its unit of time ("March
//! 2025  ·  42 items  ·  1.3 GB") on a small plaque where its label stands, as if the label grew. The summary is
//! made once per hovered range and build of the towers, not per frame.

use super::Hit;
use super::Timeline;
use super::TowersBuild;
use crate::model::{self, LabelRow, Stretch, TimeUnit, UnitSpan};
use crate::theme::{self as tm, SkyColors};
use filemar_ui_base::axis::Orientation;
use filemar_ui_base::format;
use filemar_ui_base::geom::{Rect, v2};
use filemar_ui_base::text::{Painter, Size};
use filemar_view::view_cx::ViewMut;
use filemar_view::view_roles::TIP_SEPARATOR;

/// What a summary is for: what it sums up, and the build of the towers.
#[derive(Clone, Copy, PartialEq, Eq)]
struct PlaqueKey {
    stretch: Stretch,
    towers: TowersBuild,
}

/// The summary last made: what it is for, its date and the rest (count, size).
#[derive(Default)]
pub(super) struct PlaqueCache {
    key: Option<PlaqueKey>,
    date: String,
    rest: String,
}

impl Timeline {
    /// Makes the summary of the items of `stretch` (a tower's unit, the coarser unit's for a group label, or the
    /// items without a date).
    fn summary(&mut self, vcx: &mut ViewMut<'_>, stretch: Stretch) {
        let key = PlaqueKey { stretch, towers: self.towers.placed };
        if self.plaque.key == Some(key) {
            return;
        }
        let range = self.sky.positions_in(stretch);
        let count = range.len();
        let items = self.order(&vcx.read()).map_or(&[][..], |o| o.by_pos.of(range));
        let bytes: u64 =
            items.iter().map(|&i| vcx.core.listing().item(i)).filter(|it| !it.is_dir()).map(|it| it.size).sum();
        let format = vcx.date_format();
        let mut date = std::mem::take(&mut self.plaque.date);
        let mut buf = String::new();
        match stretch {
            Stretch::NoDate => {
                date.clear();
                date.push_str(filemar_i18n::t("timeline.no_date"));
            }
            Stretch::Unit(UnitSpan { start, unit: TimeUnit::Hours }) => {
                // An hour alone does not say which day.
                model::unit_label(start, TimeUnit::Days, LabelRow::Major, &format, &mut date);
                model::unit_label(start, TimeUnit::Hours, LabelRow::Minor, &format, &mut buf);
                date.push(' ');
                date.push_str(&buf);
            }
            Stretch::Unit(UnitSpan { start, unit }) => {
                model::unit_label(start, unit, LabelRow::Major, &format, &mut date);
            }
        }
        buf.clear();
        format::thousands(count as u64, &mut buf);
        let mut rest = String::from(TIP_SEPARATOR);
        rest.push_str(&filemar_i18n::tn!("common.items", count, buf));
        if bytes > 0 {
            buf.clear();
            format::size_human(bytes, &mut buf);
            rest.push_str(TIP_SEPARATOR);
            rest.push_str(&buf);
        }
        self.plaque = PlaqueCache { key: Some(key), date, rest };
    }

    /// The plaque of the hovered tower or label.
    pub(super) fn paint_plaque(&mut self, vcx: &mut ViewMut<'_>, pt: &mut Painter, c: &SkyColors) {
        if self.input.range.is_some() || self.sky.is_empty() {
            return;
        }
        let f = self.frame;
        let small = pt.line_height(Size::Small);
        // What it sums up, and where the plaque stands: the hovered label's place, or the tower's label row; and
        // whether that label stands in the coarser unit's row.
        let (stretch, hot) = match self.hover.hovered() {
            Some(Hit::Segment(pos) | Hit::Cut { pos, .. }) => {
                let Some(i) = self.sky.tower_of(pos) else { return };
                let tower = self.sky[i];
                let along = f.zero + tower.u + self.sky.bar() / 2.0;
                let hot = if f.orientation == Orientation::Vertical {
                    let right = f.axis - tm::LABEL_OFFSET + 3.0;
                    Rect::from_min_max(v2(right - 1.0, along - small / 2.0), v2(right, along + small / 2.0))
                } else {
                    let y = f.axis + tm::LABEL_OFFSET;
                    Rect::from_min_max(v2(along - 0.5, y), v2(along + 0.5, y + small))
                };
                (tower.stretch(self.scale.unit), (hot, false))
            }
            Some(Hit::Label(stretch)) => {
                let Some(label) = self.axis.labels.iter().find(|l| l.stretch == stretch) else { return };
                let coarse = match stretch {
                    Stretch::NoDate => false,
                    Stretch::Unit(span) => span.unit != self.scale.unit,
                };
                (stretch, (label.rect, coarse))
            }
            Some(Hit::Gap(_)) | None => return,
        };
        self.summary(vcx, stretch);
        let (hot, coarse) = hot;
        let plaque = &self.plaque;
        let date = pt.shape(&plaque.date, Size::Small, c.label_major);
        let rest = pt.shape(&plaque.rest, Size::Small, c.label);
        let dw = f32::from(date.width());
        let size = v2(dw + f32::from(rest.width()) + 2.0 * tm::PLAQUE_PAD_X, small + 2.0 * tm::PLAQUE_PAD_Y);
        let area = f.area;
        let left = if f.orientation == Orientation::Horizontal {
            hot.center().x - size.x / 2.0
        } else if coarse {
            hot.left()
        } else {
            hot.right() - size.x
        };
        let left = left.min(area.right() - size.x - 2.0).max(area.left() + 2.0);
        let top = (hot.center().y - size.y / 2.0).min(area.bottom() - size.y - 2.0).max(area.top() + 2.0);
        let r = Rect::from_min_size(v2(left, top), size);
        let (fill, outline) = c.plaque();
        pt.rect(r, tm::PLAQUE_RADIUS, fill);
        pt.stroke(r, tm::PLAQUE_RADIUS, 1.0, outline);
        let (x, y) = (r.left() + tm::PLAQUE_PAD_X, r.center().y);
        pt.line(&date, x, y, Size::Small);
        pt.line(&rest, x + dw, y, Size::Small);
    }
}
