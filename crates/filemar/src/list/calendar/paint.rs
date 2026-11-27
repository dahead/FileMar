//! One frame of the calendar: the root kept fitting the tab's folder, the layout of the years and the day list, the
//! hovered spot and its tooltip, then the years (title with the year's file count, weekday and month labels, one
//! square per day in its color step, outlines for the selected, hovered and keyboard's days) and the day list. While
//! the first scan runs, the view shows its running totals.

use super::super::FileList;
use super::super::format::thousands;
use super::super::geom::{V2, v2};
use super::super::text::{Align, Painter, Size};
use super::Spot;
use super::grid::month_short;
use crate::theme::calendar::{self as ts, CalendarColors};
use chrono::Datelike;
use filemar_core::calendar::days::{self, Day};
use filemar_core::i18n::t;
use filemar_core::tr_mark;
use gpui::{Bounds, Context, Hitbox, Pixels, Window};
use std::fmt::Write as _;

/// The weekday rows that are labeled (Monday on top).
const WEEKDAYS: [(u32, &str); 3] =
    [(0, tr_mark!("calendar.monday")), (2, tr_mark!("calendar.wednesday")), (4, tr_mark!("calendar.friday"))];

impl FileList {
    pub(in crate::list) fn paint_calendar(
        &mut self,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let whole = super::super::geom::Rect::from_bounds(bounds);
        (self.core.body, self.core.origin) = (whole, whole.min);
        self.views.calendar.area = whole.shrink2(v2(ts::MARGIN, ts::MARGIN));
        self.calendar_sync(cx);
        self.calendar_sync_items();
        let colors = CalendarColors::new(self.core.palette);
        let pointer = V2::from_point(window.mouse_position());
        self.core.pointer.pos = pointer;
        let over = hitbox.is_hovered(window);
        let old_tip = self.calendar_tip().map(|t| t.1);
        let chart = self.calendar_list_place();
        let mut pt = Painter::new(window, cx);
        self.calendar_layout(chart, &mut pt);
        let free = over && self.views.calendar.press.is_none();
        self.views.calendar.hovered = if free { self.calendar_spot(pointer) } else { None };
        self.views.calendar.tip = self.views.calendar.hovered.and_then(|s| Some((self.calendar_spot_rect(s)?, s)));
        pt.rect(whole, 0.0, colors.ground);
        let empty = self.views.calendar.table.as_deref().map(|t| t.counts(self.views.calendar.kind).is_empty());
        match empty {
            None => {
                let text = self.calendar_status().unwrap_or_default();
                pt.text(chart.center(), Align::Center, &text, Size::Body, colors.text_dim);
            }
            Some(true) => {
                pt.text(chart.center(), Align::Center, t("calendar.no_dates"), Size::Body, colors.text_dim);
            }
            Some(false) => pt.clipped(chart, |pt| self.paint_calendar_years(pt, &colors)),
        }
        self.paint_calendar_list(&mut pt, &colors);
        if self.calendar_tip().map(|t| t.1) != old_tip {
            cx.notify(); // the tooltip target moved (render places it)
        }
        super::input::listen(cx.entity().downgrade(), hitbox, window);
    }

    fn paint_calendar_years(&self, pt: &mut Painter, colors: &CalendarColors) {
        let cal = &*self.views.calendar;
        let Some(table) = cal.table.as_deref() else { return };
        let counts = table.counts(cal.kind);
        let now = filemar_core::dir_reader::unix_secs(std::time::SystemTime::now());
        let today = days::of_time(now).unwrap_or(Day::MAX);
        let hovered = cal.hovered.and_then(Self::calendar_spot_days);
        let inside = |range: Option<(Day, Day)>, day: Day| range.is_some_and(|(a, z)| (a..=z).contains(&day));
        let (mut buf, mut num) = (String::new(), String::new());
        for b in &cal.blocks {
            let (first, last) = days::year_span(b.year);
            let y = b.top + ts::YEAR_HEAD * 0.45;
            buf.clear();
            let _ = write!(buf, "{}", b.year);
            let w = pt.text(v2(cal.left, y), Align::Left, &buf, Size::Map, colors.text);
            let files = counts.sum(first, last).0;
            num.clear();
            thousands(files, &mut num);
            let label = filemar_core::tn!("space.files", files as usize, num);
            pt.text(v2(cal.left + w + ts::TEXT_PAD, y), Align::Left, &label, Size::Small, colors.text_dim);
            for (row, id) in WEEKDAYS {
                let square = self.calendar_square(b.top, 0, row);
                pt.text(v2(cal.chart.left(), square.center().y), Align::Left, t(id), Size::Small, colors.text_dim);
            }
            for (r, first) in cal.months.iter().filter(|(_, f)| days::year(*f) == b.year) {
                let m0 = days::date(*first).map_or(0, |d| d.month0());
                month_short(m0, &mut buf);
                let on = cal.hovered == Some(Spot::Month(*first));
                let color = if on { colors.text } else { colors.text_dim };
                pt.text(v2(r.left(), r.center().y), Align::Left, &buf, Size::Small, color);
            }
            for col in 0..days::weeks(b.year) {
                for row in 0..7 {
                    let Some(day) = days::day_at(b.year, col, row) else { continue };
                    let r = self.calendar_square(b.top, col, row);
                    if r.bottom() < cal.chart.top() || r.top() > cal.chart.bottom() {
                        continue;
                    }
                    let n = counts.get(day).files;
                    let fill = if n == 0 && day > today { colors.future } else { colors.level(counts.level(n)) };
                    pt.rect(r, ts::RADIUS, fill);
                    if inside(cal.range, day) {
                        pt.stroke(r, ts::RADIUS, ts::OUTLINE, colors.selected);
                    } else if inside(hovered, day) {
                        pt.stroke(r, ts::RADIUS, 1.0, colors.hover);
                    }
                    if self.core.keyboard_focus && cal.cursor == Some(day) {
                        let ring = r.shrink2(v2(-ts::OUTLINE, -ts::OUTLINE));
                        pt.stroke(ring, ts::RADIUS + ts::OUTLINE, ts::OUTLINE, colors.cursor);
                    }
                }
            }
        }
    }
}
