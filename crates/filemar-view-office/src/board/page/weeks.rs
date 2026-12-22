//! The sheet with three weeks, the shown one in the middle with more room: one column per day.

use super::plates::plates;
use super::{
    CalendarPage, CardForm, CardPlace, Contents, DayField, PAGE_SIZE, PLAIN, Timing, Zone, changed_mark, due_names,
    flag, ring,
};
use crate::board::paper::{FINE_LINE, INK, LINE, RED, SOFT_INK};
use crate::dates::{short_day, week_number, weekday_name};
use crate::model::{CalendarSheet, FreeDays, Page};
use crate::print::{Ink, Side};
use filemar_fs::day::{Day, DayRange, WEEKDAYS};
use filemar_i18n::{t, tf, tn};
use filemar_ui_base::color::hex;
use filemar_ui_base::geom::{Rect, v2};

/// Where the days start, right of the weeks' numbers and below the weekdays.
const LEFT: f32 = 0.085;
const TOP: f32 = 0.05;
/// The strip at the right that folds the free days away.
const FOLD: f32 = 0.026;
/// The heights of the three weeks.
const ROWS: [f32; 3] = [0.258, 0.424, 0.258];
/// Which of them is the shown one.
const MIDDLE: usize = 1;
/// The heights of a card in the shown week and in the others.
const CARD: f32 = 0.088;
const LOW_CARD: f32 = 0.062;
const CARD_GAP: f32 = 0.006;
const CARD_MARGIN: f32 = 0.008;
/// The room for a day's number above its cards.
const HEAD: f32 = 0.041;
/// The space between the weeks and the name plates.
const PLATES_GAP: f32 = 0.026;

pub(super) fn page(page: Page, contents: &Contents<'_>) -> CalendarPage {
    let weeks = page.weeks(contents.hours);
    let is_shown = |day: Day| {
        contents.free_days == FreeDays::Shown
            || contents.hours.is_work_weekday(day.weekday())
            // A page without any day would be of no use.
            || !contents.hours.has_work_weekday()
    };
    let columns: Vec<i32> = (0..WEEKDAYS as i32).filter(|&d| is_shown(weeks[MIDDLE].first().plus(d))).collect();
    let width = (PAGE_SIZE.x - LEFT - FOLD) / columns.len() as f32;

    let mut laid = CalendarPage::blank(PLAIN);
    let bottom = TOP + ROWS.iter().sum::<f32>();
    let middle = Rect::from_min_size(v2(0.0, TOP + ROWS[0]), v2(PAGE_SIZE.x, ROWS[MIDDLE]));
    laid.print.fill(middle, hex(0xFFFDF6));
    laid.print.fill(Rect::from_min_size(middle.min, v2(LEFT - 0.004, middle.height())), hex(0xE9D8B4));
    for (column, &d) in columns.iter().enumerate() {
        let at = v2(LEFT + (column as f32 + 0.5) * width, 0.037);
        let name = weekday_name(weeks[0].first().plus(d).weekday());
        laid.print.words(name, at, Side::Middle, Ink::written(0.028, INK), width);
    }

    let mut top = TOP;
    for (row, (week, height)) in weeks.into_iter().zip(ROWS).enumerate() {
        laid.print.line(v2(0.0, top), v2(PAGE_SIZE.x, top), 0.002, LINE);
        week_head(&mut laid, week, row, top, contents);
        for (column, &d) in columns.iter().enumerate() {
            let area = Rect::from_min_size(v2(LEFT + column as f32 * width, top), v2(width, height));
            let card = if row == MIDDLE { CARD } else { LOW_CARD };
            day_column(&mut laid, week.first().plus(d), area, card, contents);
        }
        top += height;
    }
    laid.print.line(v2(0.0, bottom), v2(PAGE_SIZE.x, bottom), 0.002, LINE);
    free_days_strip(&mut laid, bottom, contents.free_days);
    plates(&mut laid, bottom + PLATES_GAP, contents);

    let today = laid.fields.iter().find(|field| field.day == contents.today).map(|field| field.area);
    if let Some(area) = today {
        ring(&mut laid.print, area.shrink2(v2(0.001, 0.003)));
    }
    let shown = laid.fields.iter().find(|field| field.day == page.at).map(|field| field.area);
    laid.date_frame =
        shown.map(|area| Rect::from_min_size(area.min + v2(0.003, 0.004), v2(area.width() - 0.006, 0.035)));
    laid
}

/// The week's number, and how many tasks lie on its folded days.
fn week_head(laid: &mut CalendarPage, week: DayRange, row: usize, top: f32, contents: &Contents<'_>) {
    /// The day of the week that decides about its number.
    const MIDWEEK: i32 = 3;
    laid.print.words(t("office.week_short"), v2(0.015, top + 0.034), Side::Start, Ink::strong(0.018, SOFT_INK), LEFT);
    let color = if row == MIDDLE { RED } else { INK };
    let number = week_number(week.first().plus(MIDWEEK)).to_string();
    laid.print.words(number, v2(0.013, top + 0.08), Side::Start, Ink::written(0.054, color), LEFT);
    if contents.free_days == FreeDays::Folded {
        let days = (0..WEEKDAYS as i32).map(|d| week.first().plus(d));
        let folded = days.filter(|day| !contents.hours.is_work_weekday(day.weekday()));
        let hidden: usize = folded.map(|day| contents.office.tasks_on(day).len()).sum();
        if hidden > 0 {
            laid.print.words(format!("+{hidden}"), v2(0.015, top + 0.125), Side::Start, Ink::strong(0.024, RED), LEFT);
        }
    }
}

fn day_column(laid: &mut CalendarPage, day: Day, area: Rect, card: f32, contents: &Contents<'_>) {
    if !contents.hours.works_on(day) {
        laid.print.hatch(area);
    }
    laid.print.line(area.min, v2(area.left(), area.bottom()), 0.0012, FINE_LINE);
    day_head(laid, day, area, contents);

    let tasks = contents.tasks_on(day);
    let step = card + CARD_GAP;
    let room = ((area.height() - HEAD) / step) as usize;
    // Where not all fit, the last place says how many are left.
    let hung = if tasks.len() > room { room.saturating_sub(1) } else { tasks.len() };
    let place = |index: usize| area.min + v2(CARD_MARGIN, HEAD + index as f32 * step);
    laid.cards.extend(tasks.iter().take(hung).enumerate().map(|(index, task)| CardPlace {
        task: task.id(),
        area: Rect::from_min_size(place(index), v2(area.width() - 2.0 * CARD_MARGIN, card)),
        form: CardForm::Paper,
    }));
    let show_day = Zone::Show(Page { sheet: CalendarSheet::Day, at: day });
    if hung < tasks.len() {
        let at = place(hung);
        let more = tn!("office.more_tasks", tasks.len() - hung);
        let ink = Ink::strong(0.0175, RED);
        laid.print.words(more, at + v2(0.006, 0.026), Side::Start, ink, area.width() - 0.03);
        laid.zones.push((Rect::from_min_size(at, v2(area.width() - 2.0 * CARD_MARGIN, card)), show_day));
    }
    laid.zones.push((Rect::from_min_size(area.min, v2(area.width(), HEAD)), show_day));
    laid.fields.push(DayField { area, day, timing: Timing::Kept });
}

/// The day's number, and beside it what is due or which holiday it is.
fn day_head(laid: &mut CalendarPage, day: Day, area: Rect, contents: &Contents<'_>) {
    /// The room for the number.
    const NUMBER: f32 = 0.082;
    let base = area.top() + 0.031;
    let color = if day < contents.today { SOFT_INK } else { INK };
    let color = if contents.day_color(day) == RED { RED } else { color };
    laid.print.words(short_day(day), v2(area.left() + 0.012, base), Side::Start, Ink::written(0.029, color), NUMBER);
    let x = area.left() + NUMBER;
    let x = x + changed_mark(&mut laid.print, day, v2(x, base - 0.003), 0.0165, contents);
    let left = area.right() - x - 0.008;
    let due = due_names(contents, day);
    match due.as_slice() {
        [] => {
            if let Some(holiday) = contents.hours.holiday(day) {
                let ink = Ink::strong(0.0165, RED);
                laid.print.words(t(holiday.label()), v2(x, base - 0.003), Side::Start, ink, left);
            }
        }
        due => {
            flag(&mut laid.print, v2(x, base), 0.019);
            let text = match due {
                [name] => name.clone(),
                several => tf!("office.several_due", several.len()),
            };
            laid.print.words(text, v2(x + 0.018, base - 0.003), Side::Start, Ink::strong(0.0175, RED), left - 0.018);
        }
    }
}

fn free_days_strip(laid: &mut CalendarPage, bottom: f32, free_days: FreeDays) {
    let area = Rect::from_min_max(v2(PAGE_SIZE.x - FOLD, TOP), v2(PAGE_SIZE.x, bottom));
    let (paper, text) = match free_days {
        FreeDays::Shown => (hex(0xE8DCC0), t("office.fold_free_days")),
        FreeDays::Folded => (hex(0xD8C7A0), t("office.unfold_free_days")),
    };
    laid.print.fill(area, paper);
    laid.print.line(area.min, v2(area.left(), bottom), 0.0015, LINE);
    laid.print.upward(text, v2(PAGE_SIZE.x - 0.0065, area.center().y), Ink::strong(0.017, SOFT_INK));
    laid.zones.push((area, Zone::SwitchFreeDays));
}
