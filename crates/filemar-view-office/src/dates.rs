//! Days as the office writes them.

use chrono::{Datelike, Weekday};
use filemar_fs::day::Day;
use filemar_i18n::{t, tf, tr_mark};
use filemar_ui_base::format::date_format;

/// Today, or the first day there is where the clock tells none.
pub(crate) fn today() -> Day {
    Day::today().unwrap_or(Day::of_date(chrono::NaiveDate::default()))
}

pub(crate) fn weekday_name(weekday: Weekday) -> &'static str {
    t(match weekday {
        Weekday::Mon => tr_mark!("office.monday"),
        Weekday::Tue => tr_mark!("office.tuesday"),
        Weekday::Wed => tr_mark!("office.wednesday"),
        Weekday::Thu => tr_mark!("office.thursday"),
        Weekday::Fri => tr_mark!("office.friday"),
        Weekday::Sat => tr_mark!("office.saturday"),
        Weekday::Sun => tr_mark!("office.sunday"),
    })
}

/// The weekday in the head of a narrow column.
pub(crate) fn weekday_short(weekday: Weekday) -> String {
    /// Letters every language's weekdays are told apart by.
    const LETTERS: usize = 2;
    weekday_name(weekday).chars().take(LETTERS).collect()
}

pub(crate) fn month_name(day: Day) -> &'static str {
    date_format().month_name(day.date().month0() as usize)
}

pub(crate) fn month_and_year(day: Day) -> String {
    format!("{} {}", month_name(day), day.year().number())
}

pub(crate) fn day_of_month(day: Day) -> u32 {
    day.date().day()
}

/// The number of the week `day` lies in, counted as ISO 8601 does.
pub(crate) fn week_number(day: Day) -> u32 {
    day.date().iso_week().week()
}

/// Day and month in numbers.
pub(crate) fn short_day(day: Day) -> String {
    day.date().format(t("office.short_day_pattern")).to_string()
}

/// The short weekday with day and month in numbers.
pub(crate) fn weekday_and_day(day: Day) -> String {
    format!("{} {}", weekday_short(day.weekday()), short_day(day))
}

/// Weekday, day and month in words.
pub(crate) fn long_day(day: Day) -> String {
    let date = day.date().format(t("office.long_day_pattern")).to_string();
    // The month's name comes from the program's language, not from the pattern.
    let date = date.replace(MONTH_PLACE, month_name(day));
    tf!("office.weekday_and_day", weekday_name(day.weekday()), date)
}

/// Stands for the month's name in the pattern of a long day.
const MONTH_PLACE: &str = "MONTH";
