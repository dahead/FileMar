//! The years' layout: one block per year with days, newest on top, scrolled vertically. A block is the year's title
//! row, the month labels above their first week's column, and seven rows of squares (Monday on top), one column per
//! week; the squares grow with the view's width. Also which day, week head or month label lies under a point, and
//! which days a spot stands for.

use super::super::geom::{Rect, V2, v2};
use super::super::text::{Painter, Size};
use super::Calendar;
use super::Spot;
use crate::theme::calendar as ts;
use chrono::NaiveDate;
use filemar_scenes::calendar::{self, Day};
use gpui::Rgba;

/// The short name of month `m0` (0 = January): its first three letters in the UI language.
pub(super) fn month_short(m0: u32, out: &mut String) {
    out.clear();
    let format = filemar_fs::listing::date_format();
    out.extend(format.month_name(m0 as usize).chars().take(3));
}

/// A year's grid in the last frame: the year and where its title row starts (window coordinates).
#[derive(Clone, Copy)]
pub(super) struct Block {
    pub(super) year: i32,
    pub(super) top: f32,
}

/// The years' part of the view: the squares' pitch, a year's height, the squares' left edge, the scroll offset, and
/// the years in view with the month labels drawn in the last frame (rectangle, first day of the month).
#[derive(Default)]
pub(super) struct Years {
    chart: Rect,
    pitch: f32,
    block_h: f32,
    left: f32,
    scroll: f32,
    blocks: Vec<Block>,
    months: Vec<(Rect, Day)>,
}

impl Years {
    /// Lays out `years` (newest first) in `chart`: the squares' pitch from the width, the years in view and their
    /// month labels (measured with `pt` in `color`).
    pub(super) fn layout(&mut self, chart: Rect, years: Option<&[i32]>, pt: &mut Painter, color: Rgba) {
        self.chart = chart;
        self.pitch = ((chart.width() - ts::LABEL_W) / ts::COLUMNS).clamp(ts::PITCH_MIN, ts::PITCH_MAX).floor();
        self.left = chart.left() + ts::LABEL_W;
        self.block_h = ts::YEAR_HEAD + ts::MONTH_HEAD + 7.0 * self.pitch + ts::YEAR_GAP;
        self.blocks.clear();
        self.months.clear();
        let Some(years) = years else { return };
        let content = years.len() as f32 * self.block_h;
        self.scroll = self.scroll.clamp(0.0, (content - chart.height()).max(0.0));
        let mut name = String::new();
        for (k, &year) in years.iter().enumerate() {
            let top = chart.top() + k as f32 * self.block_h - self.scroll;
            if top + self.block_h < chart.top() || top > chart.bottom() {
                continue;
            }
            self.blocks.push(Block { year, top });
            for m0 in 0..12 {
                let Some(first) = NaiveDate::from_ymd_opt(year, m0 + 1, 1).map(calendar::day_of_date) else { continue };
                month_short(m0, &mut name);
                let w = f32::from(pt.shape(&name, Size::Small, color).width());
                let x = self.left + calendar::day_cell(first).1 as f32 * self.pitch;
                self.months.push((Rect::from_min_size(v2(x, top + ts::YEAR_HEAD), v2(w, ts::MONTH_HEAD)), first));
            }
        }
    }

    pub(super) fn chart(&self) -> Rect {
        self.chart
    }

    /// The squares' left edge.
    pub(super) fn left(&self) -> f32 {
        self.left
    }

    pub(super) fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    pub(super) fn months(&self) -> &[(Rect, Day)] {
        &self.months
    }

    pub(super) fn scroll_by(&mut self, d: f32) {
        self.scroll += d;
    }

    pub(super) fn reset_scroll(&mut self) {
        self.scroll = 0.0;
    }

    /// The top of the squares of the year starting at `top`.
    fn grid_top(&self, top: f32) -> f32 {
        top + ts::YEAR_HEAD + ts::MONTH_HEAD
    }

    /// The square of `day` in the last frame, if its year is in view.
    pub(super) fn day_rect(&self, day: Day) -> Option<Rect> {
        let (year, col, row) = calendar::day_cell(day);
        let b = self.blocks.iter().find(|b| b.year == year)?;
        Some(self.square(b.top, col, row))
    }

    /// The square at `col` and `row` of the year starting at `top`.
    pub(super) fn square(&self, top: f32, col: u32, row: u32) -> Rect {
        let gap = (self.pitch * ts::GAP_SHARE).round().max(ts::GAP_MIN);
        let at = v2(self.left + col as f32 * self.pitch, self.grid_top(top) + row as f32 * self.pitch);
        Rect::from_min_size(at, v2(self.pitch - gap, self.pitch - gap))
    }

    /// What lies under `p` in the years: a day, a week's column head, a month's label.
    pub(super) fn spot(&self, p: V2) -> Option<Spot> {
        if !self.chart.contains(p) {
            return None;
        }
        let b = self.blocks.iter().find(|b| (b.top..b.top + self.block_h).contains(&p.y))?;
        let y = p.y - b.top;
        let col = ((p.x - self.left) / self.pitch).floor();
        if y < ts::YEAR_HEAD || col < 0.0 || col >= calendar::weeks_of_year(b.year) as f32 {
            return None;
        }
        if y < ts::YEAR_HEAD + ts::MONTH_HEAD {
            if let Some((_, first)) = self.months.iter().find(|(r, _)| r.contains(p)) {
                return Some(Spot::Month(*first));
            }
            return Some(Spot::Week(b.year, col as u32));
        }
        let row = ((y - ts::YEAR_HEAD - ts::MONTH_HEAD) / self.pitch).floor();
        if row >= 7.0 {
            return None;
        }
        calendar::day_at(b.year, col as u32, row as u32).map(Spot::Day)
    }

    /// Scrolls so that `day`'s square is in view (`years`: the years shown, newest first).
    pub(super) fn reveal(&mut self, years: &[i32], day: Day) {
        let year = calendar::day_year(day);
        let Some(k) = years.iter().position(|&y| y == year) else { return };
        let row = calendar::day_cell(day).2 as f32;
        let block = k as f32 * self.block_h;
        let square = block + ts::YEAR_HEAD + ts::MONTH_HEAD + row * self.pitch;
        let view = self.chart.height();
        // Scrolling up shows the year's title with the square.
        let wanted = if square < self.scroll {
            block
        } else if square + self.pitch > self.scroll + view {
            square + self.pitch - view
        } else {
            self.scroll
        };
        self.scroll = wanted.max(0.0);
    }
}

impl Calendar {
    /// What lies under `p`: a day, a week's column head, a month's label, or a row of the day list.
    pub(super) fn spot(&self, p: V2) -> Option<Spot> {
        if self.rows.area().contains(p) {
            return self.row_spot(p);
        }
        self.years.spot(p)
    }

    /// The days a spot stands for (`from..=to`): a day, the days of a week's column in its year, a month.
    pub(super) fn spot_days(spot: Spot) -> Option<(Day, Day)> {
        match spot {
            Spot::Day(d) => Some((d, d)),
            Spot::Week(year, col) => {
                let first = (0..7).find_map(|row| calendar::day_at(year, col, row))?;
                let last = (0..7).rev().find_map(|row| calendar::day_at(year, col, row))?;
                Some((first, last))
            }
            Spot::Month(first) => Some(calendar::month_span(first)),
            Spot::Row(_) | Spot::Folder(_) => None,
        }
    }
}
