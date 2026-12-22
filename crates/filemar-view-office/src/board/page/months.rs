//! The sheets with months: three large ones or the twelve of a year.

use super::plates::plates;
use super::{
    CalendarPage, CardForm, CardPlace, Contents, DayField, PAGE_SIZE, PLAIN, Timing, Zone, changed_mark, flag, ring,
};
use crate::board::paper::{INK, RED, SOFT_INK, frame_color};
use crate::dates::{day_of_month, month_and_year, month_name, weekday_short};
use crate::model::{CalendarSheet, Page};
use crate::print::{Ink, Side};
use filemar_fs::day::{DayRange, WEEKDAYS};
use filemar_ui_base::color::{hex, hex_alpha};
use filemar_ui_base::geom::{Rect, V2, v2};

const SIDE: f32 = 0.02;
/// How far above the page's lower edge the name plates hang.
const PLATES: f32 = 0.068;

/// How large the months are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Form {
    /// Three beside each other; a task is a bar.
    Large,
    /// The twelve of a year; a task is a dot.
    Small,
}

impl Form {
    fn columns(self) -> usize {
        match self {
            Form::Large => 3,
            Form::Small => 4,
        }
    }

    /// Where the months start and end on the page.
    fn span(self) -> (f32, f32) {
        match self {
            Form::Large => (0.03, PAGE_SIZE.y - 0.075),
            Form::Small => (0.075, PAGE_SIZE.y - 0.02),
        }
    }

    /// The room for the month's name and the weekdays.
    fn head(self) -> f32 {
        match self {
            Form::Large => 0.1,
            Form::Small => 0.05,
        }
    }

    /// The most tasks a day shows.
    fn most_tasks(self) -> usize {
        match self {
            Form::Large => 5,
            Form::Small => 3,
        }
    }

    /// Where the task `index` of the day in `area` is printed.
    fn task_area(self, index: usize, area: Rect) -> Rect {
        let index = index as f32;
        match self {
            Form::Large => {
                Rect::from_min_size(area.min + v2(0.005, 0.034 + index * 0.0195), v2(area.width() - 0.01, 0.016))
            }
            Form::Small => {
                Rect::from_min_size(v2(area.left() + 0.007 + index * 0.0165, area.bottom() - 0.0175), v2(0.014, 0.014))
            }
        }
    }
}

pub(super) fn page(page: Page, form: Form, contents: &Contents<'_>) -> CalendarPage {
    let mut laid = CalendarPage::blank(PLAIN);
    if form == Form::Small {
        let at = v2(PAGE_SIZE.x / 2.0, 0.058);
        laid.print.words(page.at.year().number().to_string(), at, Side::Middle, Ink::written(0.058, RED), 1.0);
    }
    let months = page.months();
    let columns = form.columns();
    let (top, bottom) = form.span();
    let size = v2((PAGE_SIZE.x - 2.0 * SIDE) / columns as f32, (bottom - top) / months.len().div_ceil(columns) as f32);
    for (index, days) in months.into_iter().enumerate() {
        let corner = v2(SIDE + (index % columns) as f32 * size.x, top + (index / columns) as f32 * size.y);
        month(&mut laid, days, corner, size, form, contents);
    }
    if form == Form::Large {
        plates(&mut laid, PAGE_SIZE.y - PLATES, contents);
    }
    let shown = laid.fields.iter().find(|field| field.day == page.at).map(|field| field.area);
    let height = match form {
        Form::Large => 0.031,
        Form::Small => 0.024,
    };
    laid.date_frame =
        shown.map(|area| Rect::from_min_size(area.min + v2(0.001, 0.001), v2(area.width() - 0.002, height)));
    laid
}

fn month(laid: &mut CalendarPage, days: DayRange, corner: V2, size: V2, form: Form, contents: &Contents<'_>) {
    /// The weeks a month takes at most.
    const MOST_WEEKS: i32 = 6;
    let week = WEEKDAYS as i32;
    let start = contents.hours.week_of(days.first()).first();
    let weeks = match form {
        Form::Large => days.last().days_since(start) / week + 1,
        Form::Small => MOST_WEEKS,
    };
    let field = v2((size.x - SIDE) / week as f32, (size.y - form.head() - 0.008) / weeks as f32);
    let middle = corner.x + field.x * week as f32 / 2.0;
    let color = if days.contains(contents.today) { RED } else { INK };
    let (name, base, letters) = match form {
        Form::Large => (month_and_year(days.first()), 0.046, 0.046),
        Form::Small => (month_name(days.first()).to_owned(), 0.026, 0.03),
    };
    let ink = Ink::written(letters, color);
    laid.print.words(name, v2(middle, corner.y + base), Side::Middle, ink, size.x);
    let head = Rect::from_min_size(corner, v2(field.x * week as f32, form.head()));
    if form == Form::Small {
        laid.zones.push((head, Zone::Show(Page { sheet: CalendarSheet::Months, at: days.first() })));
    }
    for d in 0..week {
        let at = v2(corner.x + (d as f32 + 0.5) * field.x, head.bottom() - 0.008);
        let letters = match form {
            Form::Large => 0.02,
            Form::Small => 0.0145,
        };
        let name = weekday_short(start.plus(d).weekday());
        laid.print.words(name, at, Side::Middle, Ink::strong(letters, SOFT_INK), field.x);
    }
    for index in 0..=days.last().days_since(days.first()) {
        let day = days.first().plus(index);
        let place = day.days_since(start);
        let at = v2(corner.x + (place % week) as f32 * field.x, head.bottom() + (place / week) as f32 * field.y);
        day_field(laid, DayField { area: Rect::from_min_size(at, field), day, timing: Timing::Kept }, form, contents);
    }
}

fn day_field(laid: &mut CalendarPage, field: DayField, form: Form, contents: &Contents<'_>) {
    const RULE: f32 = 0.001;
    let DayField { area, day, .. } = field;
    if !contents.hours.works_on(day) {
        laid.print.fill(area, hex_alpha(0xD9CDB6, 0.53));
    }
    let number = day_of_month(day).to_string();
    let color = contents.day_color(day);
    match form {
        Form::Large => {
            laid.print.frame(area, RULE, hex(0xC2B59C));
            let ink = Ink::written(0.024, color);
            laid.print.words(number, area.min + v2(0.007, 0.025), Side::Start, ink, area.width());
            let beside = area.min + v2(0.037, 0.024);
            changed_mark(&mut laid.print, day, beside, 0.0125, contents);
            if contents.office.due_on(day).next().is_some() {
                flag(&mut laid.print, v2(area.right() - 0.02, area.top() + 0.026), 0.016);
            }
        }
        Form::Small => {
            let ink = Ink::strong(0.018, color);
            laid.print.words(number, area.min + v2(0.007, 0.0195), Side::Start, ink, area.width());
        }
    }
    if day == contents.today {
        ring(&mut laid.print, area);
    }
    for (index, task) in contents.tasks_on(day).into_iter().take(form.most_tasks()).enumerate() {
        let place = form.task_area(index, area);
        let color = frame_color(contents.office.colors_of(task), contents.tags);
        let found = contents.search.finds_task(contents.office, task);
        let faint = task.status().is_done() || !found;
        laid.print.fill(place, gpui::Rgba { a: if faint { 0.3 } else { 1.0 }, ..color });
        laid.cards.push(CardPlace { task: task.id(), area: place, form: CardForm::Printed });
    }
    laid.zones.push((area, Zone::Show(Page { sheet: CalendarSheet::Day, at: day })));
    laid.fields.push(field);
}
