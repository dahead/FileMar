//! The tooltips of the timeline: a segment's (its name, date and size), a jump's over empty units (the two dots on
//! the axis name the empty span, "7 months empty") and a cut tower's (its fade says how much taller the tower really
//! is and how many items the fade hides, "3.8× taller  ·  214 items hidden"); only as tooltips, never as lasting
//! text in the view.

use super::{Hit, Timeline};
use crate::model::{self, TimeUnit};
use crate::theme as tm;
use filemar_fs::listing::ItemIx;
use filemar_fs::time::Timestamp;
use filemar_i18n::{tf, tn};
use filemar_ui_base::format;
use filemar_ui_base::geom::{Rect, v2};
use filemar_view::view_cx::ViewRead;
use filemar_view::view_roles::TIP_SEPARATOR;

impl Timeline {
    /// The dots of the jump before tower `i` on screen: the room between the two towers, a little to either side
    /// of the axis.
    pub(super) fn gap_rect(&self, i: usize) -> Option<Rect> {
        let (prev, t) = (self.sky.towers().get(i.checked_sub(1)?)?, self.sky.towers().get(i)?);
        Some(self.frame.rect(prev.u + self.bar(), t.u, -tm::GAP_HOT, tm::GAP_HOT))
    }

    /// The fade of cut tower `i` on screen, with the mark above it.
    fn fade_rect(&self, i: usize) -> Option<Rect> {
        let u = self.sky.towers().get(i)?.u;
        let st = self.stand(i, 1.0);
        Some(self.frame.rect(u, u + self.bar(), st.h - st.fade(), st.mark().1))
    }
}

impl Timeline {
    /// The hovered segment for its tooltip (a thin one gets a slightly larger target).
    pub(super) fn tip(&self, vcx: &ViewRead<'_>) -> Option<(Rect, ItemIx)> {
        let Some(Hit::Segment(pos)) = self.hover.hovered() else { return None };
        let &item = self.order(vcx)?.by_pos.get(pos)?;
        if self.input.range.is_some() {
            return None;
        }
        let r = self.segment_rect(pos)?;
        let grow = v2(((8.0 - r.width()) / 2.0).max(0.0), ((8.0 - r.height()) / 2.0).max(0.0));
        Some((Rect::from_min_max(r.min - grow, r.max + grow), item))
    }

    /// The tooltip of a segment: name, date and size (a folder: its count of entries, once counted).
    pub(crate) fn tip_text(&self, vcx: &ViewRead<'_>, item: ItemIx) -> String {
        let i = item;
        let mut text = vcx.display_name(i).to_owned();
        let mut buf = String::new();
        vcx.date_format().write(self.item_time(vcx, i), Timestamp::now(), &mut buf);
        if !buf.is_empty() {
            text.push_str(TIP_SEPARATOR);
            text.push_str(&buf);
        }
        buf.clear();
        if vcx.core.listing().item(i).is_dir() {
            if let Some(n) = self.folder_count(vcx, item) {
                format::thousands(u64::from(n), &mut buf);
                buf = tn!("common.items", n as usize, buf);
            }
        } else {
            format::size_human(vcx.core.listing().item(i).size, &mut buf);
        }
        if !buf.is_empty() {
            text.push_str(TIP_SEPARATOR);
            text.push_str(&buf);
        }
        text
    }

    /// The tooltip of a mark (the hovered jump's dots or cut tower's fade) on screen, and a key of what it shows.
    pub(crate) fn mark_tip(&self, vcx: &ViewRead<'_>) -> Option<(Rect, u64)> {
        if !(vcx.core.mode() == crate::MODE) || self.input.range.is_some() {
            return None;
        }
        let (kind, i, rect) = match self.hover.hovered()? {
            Hit::Gap(i) => (1u64, i, self.gap_rect(i)?),
            Hit::Cut { tower, .. } => (2, tower, self.fade_rect(tower)?),
            Hit::Segment(_) | Hit::Label(..) => return None,
        };
        Some((rect, kind << 56 | (self.towers.placed & 0xFF_FFFF) << 32 | i as u64))
    }

    /// The text of the mark's tooltip: the empty span a jump skips, or how much taller a cut tower is and how many
    /// items its fade hides.
    pub(crate) fn mark_tip_text(&self) -> String {
        let mut buf = String::new();
        match self.hover.hovered() {
            Some(Hit::Gap(i)) => {
                let (Some(prev), Some(t)) =
                    (i.checked_sub(1).and_then(|p| self.sky.towers().get(p)), self.sky.towers().get(i))
                else {
                    return String::new();
                };
                // A jump lies between two units of time.
                let (Some(before), Some(after)) = (prev.when.time(), t.when.time()) else { return String::new() };
                let first_empty = model::next_unit(before, self.scale.unit);
                let n = model::count_units(first_empty, after.add_secs(-1), self.scale.unit, model::NO_CAP);
                format::thousands(n as u64, &mut buf);
                match self.scale.unit {
                    TimeUnit::Years => tn!("timeline.empty_years", n, buf),
                    TimeUnit::Months => tn!("timeline.empty_months", n, buf),
                    TimeUnit::Days => tn!("timeline.empty_days", n, buf),
                    TimeUnit::Hours => tn!("timeline.empty_hours", n, buf),
                }
            }
            Some(Hit::Cut { tower, .. }) => {
                let Some(t) = self.sky.towers().get(tower) else { return String::new() };
                let hidden = t.positions().end - self.first_hidden(tower, self.stand(tower, 1.0));
                format::decimal(f64::from(t.units / self.sky.reference().max(1e-3)), 1, &mut buf);
                let mut text = tf!("timeline.cut_taller", buf);
                if hidden > 0 {
                    buf.clear();
                    format::thousands(hidden as u64, &mut buf);
                    text.push_str(TIP_SEPARATOR);
                    text.push_str(&tn!("timeline.cut_hidden", hidden, buf));
                }
                text
            }
            _ => String::new(),
        }
    }
}
