//! The years' layout: one block per year with days, newest on top, scrolled vertically. A block is the year's title
//! row, the month labels above their first week's column, and seven rows of squares (Monday on top), one column per
//! week; the squares grow with the view's width. Also which day, week head or month label lies under a point, and
//! which days a spot stands for.

use super::super::FileList;
use super::super::geom::{Rect, V2, v2};
use super::super::text::{Painter, Size};
use super::{Block, Spot};
use crate::theme::calendar as ts;
use chrono::NaiveDate;
use filemar_core::calendar::days::{self, Day};

/// The short name of month `m0` (0 = January): its first three letters in the UI language.
pub(super) fn month_short(m0: u32, out: &mut String) {
    out.clear();
    let format = filemar_core::datetime::current();
    out.extend(format.month_name(m0 as usize).chars().take(3));
}

impl FileList {
    /// Lays out the years in `chart`: the squares' pitch from the width, the years in view and their month labels
    /// (measured with `pt`).
    pub(super) fn calendar_layout(&mut self, chart: Rect, pt: &mut Painter) {
        let cal = &mut *self.views.calendar;
        cal.chart = chart;
        cal.pitch = ((chart.width() - ts::LABEL_W) / ts::COLUMNS).clamp(ts::PITCH_MIN, ts::PITCH_MAX).floor();
        cal.left = chart.left() + ts::LABEL_W;
        cal.block_h = ts::YEAR_HEAD + ts::MONTH_HEAD + 7.0 * cal.pitch + ts::YEAR_GAP;
        cal.blocks.clear();
        cal.months.clear();
        let Some(table) = cal.table.clone() else { return };
        let years = table.counts(cal.kind).years();
        let content = years.len() as f32 * cal.block_h;
        cal.scroll = cal.scroll.clamp(0.0, (content - chart.height()).max(0.0));
        let mut name = String::new();
        for (k, &year) in years.iter().enumerate() {
            let top = chart.top() + k as f32 * cal.block_h - cal.scroll;
            if top + cal.block_h < chart.top() || top > chart.bottom() {
                continue;
            }
            cal.blocks.push(Block { year, top });
            for m0 in 0..12 {
                let Some(first) = NaiveDate::from_ymd_opt(year, m0 + 1, 1).map(days::of_date) else { continue };
                month_short(m0, &mut name);
                let w = f32::from(pt.shape(&name, Size::Small, self.core.palette.text_secondary).width());
                let x = cal.left + days::cell(first).1 as f32 * cal.pitch;
                cal.months.push((Rect::from_min_size(v2(x, top + ts::YEAR_HEAD), v2(w, ts::MONTH_HEAD)), first));
            }
        }
    }

    /// The top of the squares of the year starting at `top`.
    pub(super) fn calendar_grid_top(&self, top: f32) -> f32 {
        top + ts::YEAR_HEAD + ts::MONTH_HEAD
    }

    /// The square of `day` in the last frame, if its year is in view.
    pub(super) fn calendar_day_rect(&self, day: Day) -> Option<Rect> {
        let cal = &*self.views.calendar;
        let (year, col, row) = days::cell(day);
        let b = cal.blocks.iter().find(|b| b.year == year)?;
        Some(self.calendar_square(b.top, col, row))
    }

    /// The square at `col` and `row` of the year starting at `top`.
    pub(super) fn calendar_square(&self, top: f32, col: u32, row: u32) -> Rect {
        let cal = &*self.views.calendar;
        let gap = (cal.pitch * ts::GAP_SHARE).round().max(ts::GAP_MIN);
        let at = v2(cal.left + col as f32 * cal.pitch, self.calendar_grid_top(top) + row as f32 * cal.pitch);
        Rect::from_min_size(at, v2(cal.pitch - gap, cal.pitch - gap))
    }

    /// What lies under `p`: a day, a week's column head, a month's label, or a row of the day list.
    pub(super) fn calendar_spot(&self, p: V2) -> Option<Spot> {
        let cal = &*self.views.calendar;
        if cal.list_area.contains(p) {
            return self.calendar_row_spot(p);
        }
        if !cal.chart.contains(p) {
            return None;
        }
        let b = cal.blocks.iter().find(|b| (b.top..b.top + cal.block_h).contains(&p.y))?;
        let y = p.y - b.top;
        let col = ((p.x - cal.left) / cal.pitch).floor();
        if y < ts::YEAR_HEAD || col < 0.0 || col >= days::weeks(b.year) as f32 {
            return None;
        }
        if y < ts::YEAR_HEAD + ts::MONTH_HEAD {
            if let Some((_, first)) = cal.months.iter().find(|(r, _)| r.contains(p)) {
                return Some(Spot::Month(*first));
            }
            return Some(Spot::Week(b.year, col as u32));
        }
        let row = ((y - ts::YEAR_HEAD - ts::MONTH_HEAD) / cal.pitch).floor();
        if row >= 7.0 {
            return None;
        }
        days::day_at(b.year, col as u32, row as u32).map(Spot::Day)
    }

    /// The days a spot stands for (`from..=to`): a day, the days of a week's column in its year, a month.
    pub(super) fn calendar_spot_days(spot: Spot) -> Option<(Day, Day)> {
        match spot {
            Spot::Day(d) => Some((d, d)),
            Spot::Week(year, col) => {
                let first = (0..7).find_map(|row| days::day_at(year, col, row))?;
                let last = (0..7).rev().find_map(|row| days::day_at(year, col, row))?;
                Some((first, last))
            }
            Spot::Month(first) => Some(days::month_span(first)),
            Spot::Row(_) | Spot::Folder(_) => None,
        }
    }

    /// Scrolls the years so that `day`'s square is in view.
    pub(super) fn calendar_reveal(&mut self, day: Day) {
        let cal = &*self.views.calendar;
        let Some(table) = cal.table.as_deref() else { return };
        let year = days::year(day);
        let Some(k) = table.counts(cal.kind).years().iter().position(|&y| y == year) else { return };
        let row = days::cell(day).2 as f32;
        let block = k as f32 * cal.block_h;
        let square = block + ts::YEAR_HEAD + ts::MONTH_HEAD + row * cal.pitch;
        let view = cal.chart.height();
        // Scrolling up shows the year's title with the square.
        let wanted = if square < cal.scroll {
            block
        } else if square + cal.pitch > cal.scroll + view {
            square + cal.pitch - view
        } else {
            cal.scroll
        };
        self.views.calendar.scroll = wanted.max(0.0);
    }
}
