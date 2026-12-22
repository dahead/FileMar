//! One frame of the calendar: the root kept fitting the tab's folder, the layout of the years and the day list, the
//! hovered spot and its tooltip, then the years (title with the year's file count, weekday and month labels, one
//! square per day in its color step, outlines for the selected, hovered and keyboard's days) and the day list. While
//! the first scan runs, the view shows its running totals.

use super::Calendar;
use super::Spot;
use super::Tip;
use super::grid::month_short;
use crate::model::YearGrid;
use crate::theme::{self as ts, CalendarColors};
use chrono::Datelike;
use filemar_fs::day::{Day, WEEKDAYS};
use filemar_i18n::t;
use filemar_i18n::tr_mark;
use filemar_ui_base::format::thousands;
use filemar_ui_base::geom::{V2, v2};
use filemar_ui_base::text::{Align, Painter, Size};
use filemar_view::view_cx::{ViewMut, ViewRead};
use gpui::App;
use gpui::{Bounds, Hitbox, Pixels, Window};
use std::fmt::Write as _;

/// The weekday rows that are labeled (Monday on top).
const LABELED: [WeekdayLabel; 3] = [
    WeekdayLabel { row: 0, text: tr_mark!("calendar.monday") },
    WeekdayLabel { row: 2, text: tr_mark!("calendar.wednesday") },
    WeekdayLabel { row: 4, text: tr_mark!("calendar.friday") },
];

/// A weekday's label left of its row: the row, and the label's message id.
struct WeekdayLabel {
    row: u32,
    text: &'static str,
}

impl Calendar {
    pub(crate) fn paint_frame(
        &mut self,
        vcx: &mut ViewMut<'_>,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let whole = filemar_ui_base::geom::Rect::from_bounds(bounds);
        vcx.core.viewport_mut().set_body(whole);
        vcx.core.viewport_mut().set_origin(whole.min);
        self.area = whole.shrink2(v2(ts::MARGIN, ts::MARGIN));
        self.sync(vcx);
        self.sync_items(vcx);
        let colors = CalendarColors::new(vcx.core.palette());
        let pointer = V2::from_point(window.mouse_position());
        vcx.core.pointer_mut().pos = pointer;
        let over = hitbox.is_hovered(window);
        let old_tip = self.tip_at(&vcx.read()).map(|t| t.tip);
        let chart = self.rows.place(self.area, self.days.files().len());
        let mut pt = Painter::new(window, cx);
        let years = self.slot.model().map(|t| t.counts(self.kind).years());
        self.years.layout(chart, years, &mut pt, vcx.core.palette().text_secondary);
        let free = over && self.press.is_none();
        let hovered = if free { self.spot(pointer) } else { None };
        let tip = hovered.and_then(Tip::of).and_then(|tip| Some((self.tip_rect(tip)?, tip)));
        self.hover.set(hovered, tip);
        pt.rect(whole, 0.0, colors.ground);
        let empty = self.slot.model().map(|t| t.counts(self.kind).is_empty());
        match empty {
            None => {
                let text = self.status_line(&vcx.read()).unwrap_or_default();
                pt.text(chart.center(), Align::Center, &text, Size::Body, colors.text_dim);
            }
            Some(true) => {
                pt.text(chart.center(), Align::Center, t("calendar.no_dates"), Size::Body, colors.text_dim);
            }
            Some(false) => pt.clipped(chart, |pt| self.paint_calendar_years(&vcx.read(), pt, &colors)),
        }
        self.paint_calendar_list(&vcx.read(), &mut pt, &colors);
        if self.tip_at(&vcx.read()).map(|t| t.tip) != old_tip {
            vcx.notify(); // the tooltip target moved (render places it)
        }
    }

    fn paint_calendar_years(&self, vcx: &ViewRead<'_>, pt: &mut Painter, colors: &CalendarColors) {
        let Some(table) = self.slot.model() else { return };
        let counts = table.counts(self.kind);
        let today = Day::today();
        let hovered = self.hover.hovered().and_then(Self::spot_days);
        let (years, left, chart) = (&self.years, self.years.left(), self.years.chart());
        let (mut buf, mut num) = (String::new(), String::new());
        for b in years.blocks() {
            let y = b.top + ts::YEAR_HEAD * 0.45;
            buf.clear();
            let _ = write!(buf, "{}", b.year.number());
            let w = pt.text(v2(left, y), Align::Left, &buf, Size::Map, colors.text);
            let files = counts.sum(b.year.days()).files;
            num.clear();
            thousands(files, &mut num);
            let label = filemar_i18n::tn!("space.files", files as usize, num);
            pt.text(v2(left + w + ts::TEXT_PAD, y), Align::Left, &label, Size::Small, colors.text_dim);
            for label in LABELED {
                let at = v2(chart.left(), years.square(b.top, 0, label.row).center().y);
                pt.text(at, Align::Left, t(label.text), Size::Small, colors.text_dim);
            }
            for month in years.months().iter().filter(|m| m.first.year() == b.year) {
                let m0 = month.first.date().month0();
                month_short(m0, &mut buf);
                let on = self.hover.is_hovered(Spot::Month(month.first));
                let color = if on { colors.text } else { colors.text_dim };
                pt.text(v2(month.rect.left(), month.rect.center().y), Align::Left, &buf, Size::Small, color);
            }
            for col in 0..YearGrid(b.year).weeks() {
                for row in 0..WEEKDAYS {
                    let Some(day) = YearGrid(b.year).day_at(col, row) else { continue };
                    let r = years.square(b.top, col, row);
                    if r.bottom() < chart.top() || r.top() > chart.bottom() {
                        continue;
                    }
                    let fill = match counts.level(counts.get(day)) {
                        None if today.is_some_and(|today| day > today) => colors.future,
                        level => colors.level(level),
                    };
                    pt.rect(r, ts::RADIUS, fill);
                    if self.days.range().is_some_and(|days| days.contains(day)) {
                        pt.stroke(r, ts::RADIUS, ts::OUTLINE, colors.selected);
                    } else if hovered.is_some_and(|days| days.contains(day)) {
                        pt.stroke(r, ts::RADIUS, 1.0, colors.hover);
                    }
                    if vcx.core.viewport().keyboard_focus() && self.day_picks.is_cursor(day) {
                        let ring = r.shrink2(v2(-ts::OUTLINE, -ts::OUTLINE));
                        pt.stroke(ring, ts::RADIUS + ts::OUTLINE, ts::OUTLINE, colors.cursor);
                    }
                }
            }
        }
    }
}
