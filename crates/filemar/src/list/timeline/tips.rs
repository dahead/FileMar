//! The tooltips of the timeline: a segment's (its name, date and size), a jump's over empty units (the two dots on
//! the axis name the empty span, "7 months empty") and a cut tower's (its fade says how much taller the tower really
//! is and how many items the fade hides, "3.8× taller  ·  214 items hidden"); only as tooltips, never as lasting
//! text in the view.

use super::super::FileList;
use super::super::format;
use super::super::geom::{Rect, v2};
use super::{Hit, Timeline};
use crate::theme::timeline as tm;
use filemar_core::timeline::{TimeUnit, calendar};
use filemar_core::{tf, tn};

impl Timeline {
    /// The dots of the jump before tower `i` on screen: the room between the two towers, a little to either side
    /// of the axis.
    pub(super) fn gap_rect(&self, i: usize) -> Option<Rect> {
        let (prev, t) = (self.sky.towers.get(i.checked_sub(1)?)?, self.sky.towers.get(i)?);
        Some(self.frame.rect(prev.u + self.bar(), t.u, -tm::GAP_HOT, tm::GAP_HOT))
    }

    /// The fade of cut tower `i` on screen, with the mark above it.
    fn fade_rect(&self, i: usize) -> Option<Rect> {
        let u = self.sky.towers.get(i)?.u;
        let st = self.stand(i, 1.0);
        Some(self.frame.rect(u, u + self.bar(), st.h - st.fade(), st.mark().1))
    }
}

impl FileList {
    /// The hovered segment for its tooltip (a thin one gets a slightly larger target).
    pub(super) fn timeline_tip(&self) -> Option<(Rect, u32)> {
        let tl = &*self.views.timeline;
        let Some(Hit::Segment(pos)) = tl.hovered else { return None };
        if tl.input.range.is_some() {
            return None;
        }
        let r = tl.segment_rect(pos)?;
        let grow = v2(((8.0 - r.width()) / 2.0).max(0.0), ((8.0 - r.height()) / 2.0).max(0.0));
        Some((Rect::from_min_max(r.min - grow, r.max + grow), tl.by_pos[pos]))
    }

    /// The tooltip of a segment: name, date and size (a folder: its count of entries, once counted).
    pub(in crate::list) fn timeline_tip_text(&self, item: u32) -> String {
        let i = item as usize;
        let mut text = self.display_name(i).to_owned();
        let mut buf = String::new();
        filemar_core::datetime::current().write(self.timeline_time(i), filemar_core::datetime::now(), &mut buf);
        if !buf.is_empty() {
            text.push_str("  ·  ");
            text.push_str(&buf);
        }
        buf.clear();
        if self.core.listing.item(i).is_dir() {
            if let Some(n) = self.timeline_folder_count(item) {
                format::thousands(u64::from(n), &mut buf);
                buf = tn!("common.items", n as usize, buf);
            }
        } else {
            format::size_human(self.core.listing.item(i).size, &mut buf);
        }
        if !buf.is_empty() {
            text.push_str("  ·  ");
            text.push_str(&buf);
        }
        text
    }

    /// The tooltip of a mark (the hovered jump's dots or cut tower's fade) on screen, and a key of what it shows.
    pub(in crate::list) fn timeline_mark_tip(&self) -> Option<(Rect, u64)> {
        let tl = &*self.views.timeline;
        if !self.is_timeline() || tl.input.range.is_some() {
            return None;
        }
        let (kind, i, rect) = match tl.hovered? {
            Hit::Gap(i) => (1u64, i, tl.gap_rect(i)?),
            Hit::Cut { tower, .. } => (2, tower, tl.fade_rect(tower)?),
            Hit::Segment(_) | Hit::Label(..) => return None,
        };
        Some((rect, kind << 56 | (tl.placed & 0xFF_FFFF) << 32 | i as u64))
    }

    /// The text of the mark's tooltip: the empty span a jump skips, or how much taller a cut tower is and how many
    /// items its fade hides.
    pub(in crate::list) fn timeline_mark_tip_text(&self) -> String {
        let tl = &*self.views.timeline;
        let mut buf = String::new();
        match tl.hovered {
            Some(Hit::Gap(i)) => {
                let (Some(prev), Some(t)) = (i.checked_sub(1).and_then(|p| tl.sky.towers.get(p)), tl.sky.towers.get(i))
                else {
                    return String::new();
                };
                let n = calendar::count(calendar::next(prev.start, tl.unit), t.start - 1, tl.unit, usize::MAX);
                format::thousands(n as u64, &mut buf);
                match tl.unit {
                    TimeUnit::Years => tn!("timeline.empty_years", n, buf),
                    TimeUnit::Months => tn!("timeline.empty_months", n, buf),
                    TimeUnit::Days => tn!("timeline.empty_days", n, buf),
                    TimeUnit::Hours => tn!("timeline.empty_hours", n, buf),
                }
            }
            Some(Hit::Cut { tower, .. }) => {
                let Some(t) = tl.sky.towers.get(tower) else { return String::new() };
                let hidden = t.positions().end - tl.first_hidden(tower, tl.stand(tower, 1.0));
                format::decimal(f64::from(t.units / tl.sky.reference.max(1e-3)), 1, &mut buf);
                let mut text = tf!("timeline.cut_taller", buf);
                if hidden > 0 {
                    buf.clear();
                    format::thousands(hidden as u64, &mut buf);
                    text.push_str("  ·  ");
                    text.push_str(&tn!("timeline.cut_hidden", hidden, buf));
                }
                text
            }
            _ => String::new(),
        }
    }
}
