//! One frame of the calendar: the root kept fitting the tab's folder, the layout of the years and the day list, the
//! hovered spot and its tooltip, then the years (title with the year's file count, weekday and month labels, one
//! square per day in its color step, outlines for the selected, hovered and keyboard's days) and the day list. While
//! the first scan runs, the view shows its running totals.

use super::super::FileList;
use super::super::geom::{V2, v2};
use super::super::text::{Align, Painter, Size};
use super::Calendar;
use super::Spot;
use super::grid::month_short;
use crate::format::thousands;
use crate::list::view_cx::{ViewMut, ViewRead};
use crate::theme::calendar::{self as ts, CalendarColors};
use chrono::Datelike;
use filemar_i18n::t;
use filemar_i18n::tr_mark;
use filemar_scenes::calendar::{self, Day};
use gpui::{Bounds, Context, Hitbox, Pixels, Window};
use std::fmt::Write as _;

/// The weekday rows that are labeled (Monday on top).
const WEEKDAYS: [(u32, &str); 3] =
    [(0, tr_mark!("calendar.monday")), (2, tr_mark!("calendar.wednesday")), (4, tr_mark!("calendar.friday"))];

impl Calendar {
    pub(in crate::list) fn paint_frame(
        &mut self,
        vcx: &mut ViewMut<'_>,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut Context<FileList>,
    ) {
        let whole = super::super::geom::Rect::from_bounds(bounds);
        vcx.core.viewport_mut().set_body(whole);
        vcx.core.viewport_mut().set_origin(whole.min);
        self.area = whole.shrink2(v2(ts::MARGIN, ts::MARGIN));
        self.sync(vcx, cx);
        self.sync_items(vcx);
        let colors = CalendarColors::new(vcx.core.palette());
        let pointer = V2::from_point(window.mouse_position());
        vcx.core.pointer_mut().pos = pointer;
        let over = hitbox.is_hovered(window);
        let old_tip = self.tip_spot(&vcx.read()).map(|t| t.1);
        let chart = self.rows.place(self.area, self.days.files().len());
        let mut pt = Painter::new(window, cx);
        let years = self.slot.model().map(|t| t.counts(self.kind).years());
        self.years.layout(chart, years, &mut pt, vcx.core.palette().text_secondary);
        let free = over && self.press.is_none();
        let hovered = if free { self.spot(pointer) } else { None };
        let tip = hovered.and_then(|s| Some((self.spot_rect(s)?, s)));
        self.hover.set(hovered, tip);
        pt.rect(whole, 0.0, colors.ground);
        let empty = self.slot.model().map(|t| t.counts(self.kind).is_empty());
        match empty {
            None => {
                let text = self.status(&vcx.read()).unwrap_or_default();
                pt.text(chart.center(), Align::Center, &text, Size::Body, colors.text_dim);
            }
            Some(true) => {
                pt.text(chart.center(), Align::Center, t("calendar.no_dates"), Size::Body, colors.text_dim);
            }
            Some(false) => pt.clipped(chart, |pt| self.paint_calendar_years(&vcx.read(), pt, &colors)),
        }
        self.paint_calendar_list(&vcx.read(), &mut pt, &colors);
        if self.tip_spot(&vcx.read()).map(|t| t.1) != old_tip {
            cx.notify(); // the tooltip target moved (render places it)
        }
        super::input::listen(cx.entity().downgrade(), hitbox, window);
    }

    fn paint_calendar_years(&self, vcx: &ViewRead<'_>, pt: &mut Painter, colors: &CalendarColors) {
        let Some(table) = self.slot.model() else { return };
        let counts = table.counts(self.kind);
        let now = filemar_fs::listing::unix_secs(std::time::SystemTime::now());
        let today = calendar::day_of_time(now).unwrap_or(Day::MAX);
        let hovered = self.hover.hovered().and_then(Self::spot_days);
        let (years, left, chart) = (&self.years, self.years.left(), self.years.chart());
        let inside = |range: Option<(Day, Day)>, day: Day| range.is_some_and(|(a, z)| (a..=z).contains(&day));
        let (mut buf, mut num) = (String::new(), String::new());
        for b in years.blocks() {
            let (first, last) = calendar::year_span(b.year);
            let y = b.top + ts::YEAR_HEAD * 0.45;
            buf.clear();
            let _ = write!(buf, "{}", b.year);
            let w = pt.text(v2(left, y), Align::Left, &buf, Size::Map, colors.text);
            let files = counts.sum(first, last).0;
            num.clear();
            thousands(files, &mut num);
            let label = filemar_i18n::tn!("space.files", files as usize, num);
            pt.text(v2(left + w + ts::TEXT_PAD, y), Align::Left, &label, Size::Small, colors.text_dim);
            for (row, id) in WEEKDAYS {
                let square = years.square(b.top, 0, row);
                pt.text(v2(chart.left(), square.center().y), Align::Left, t(id), Size::Small, colors.text_dim);
            }
            for (r, first) in years.months().iter().filter(|(_, f)| calendar::day_year(*f) == b.year) {
                let m0 = calendar::day_date(*first).map_or(0, |d| d.month0());
                month_short(m0, &mut buf);
                let on = self.hover.is_hovered(Spot::Month(*first));
                let color = if on { colors.text } else { colors.text_dim };
                pt.text(v2(r.left(), r.center().y), Align::Left, &buf, Size::Small, color);
            }
            for col in 0..calendar::weeks_of_year(b.year) {
                for row in 0..7 {
                    let Some(day) = calendar::day_at(b.year, col, row) else { continue };
                    let r = years.square(b.top, col, row);
                    if r.bottom() < chart.top() || r.top() > chart.bottom() {
                        continue;
                    }
                    let n = counts.get(day).files;
                    let fill = if n == 0 && day > today { colors.future } else { colors.level(counts.level(n)) };
                    pt.rect(r, ts::RADIUS, fill);
                    if inside(self.days.range(), day) {
                        pt.stroke(r, ts::RADIUS, ts::OUTLINE, colors.selected);
                    } else if inside(hovered, day) {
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
