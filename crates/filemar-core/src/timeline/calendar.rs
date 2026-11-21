//! Local calendar boundaries of the [`Level`]s: where the unit holding a time starts, where the next one starts,
//! their labels, and the length of an empty stretch in words. Days start at local midnight (or the first valid time
//! after it where the clocks jump at midnight); weeks start on the language's first weekday and are cut at month
//! boundaries.

use super::Level;
use crate::datetime::{DateFormat, day_start};
use chrono::{DateTime, Datelike, Days, Local, Months, NaiveDate, TimeZone, Timelike, Weekday};
use std::fmt::Write;

/// The first day of the week in the current language: Sunday in English, Monday elsewhere.
pub fn week_start() -> Weekday {
    if crate::i18n::language().code() == "en" { Weekday::Sun } else { Weekday::Mon }
}

/// The local time of `t`.
pub fn local(t: i64) -> Option<DateTime<Local>> {
    Local.timestamp_opt(t, 0).single().or_else(|| Local.timestamp_opt(t, 0).earliest())
}

/// Start of the local day `date`, falling back to UTC midnight for a date the time zone cannot place.
pub fn start_of_day(date: NaiveDate) -> i64 {
    day_start(&Local, date).unwrap_or_else(|| date.and_hms_opt(0, 0, 0).map_or(0, |d| d.and_utc().timestamp()))
}

fn first_of_month(date: NaiveDate) -> NaiveDate {
    date.with_day(1).unwrap_or(date)
}

/// The first day of the date-based unit (decade down to day) holding `date`.
pub fn unit_start(date: NaiveDate, level: Level, ws: Weekday) -> NaiveDate {
    let ymd = |y: i32, m: u32| NaiveDate::from_ymd_opt(y, m, 1).unwrap_or(date);
    match level {
        Level::Decade => ymd(date.year().div_euclid(10) * 10, 1),
        Level::Year => ymd(date.year(), 1),
        Level::Quarter => ymd(date.year(), (date.month0() / 3) * 3 + 1),
        Level::Month => first_of_month(date),
        Level::Week => {
            let back = u64::from(date.weekday().days_since(ws));
            let start = date.checked_sub_days(Days::new(back)).unwrap_or(date);
            start.max(first_of_month(date))
        }
        Level::Day | Level::Hour | Level::Minute => date,
    }
}

/// The first day of the date-based unit after the one holding `date`.
pub fn unit_next(date: NaiveDate, level: Level, ws: Weekday) -> NaiveDate {
    let start = unit_start(date, level, ws);
    let months = |n: u32| start.checked_add_months(Months::new(n));
    let next = match level {
        Level::Decade => months(120),
        Level::Year => months(12),
        Level::Quarter => months(3),
        Level::Month => months(1),
        Level::Week => {
            let week = start.checked_add_days(Days::new(7 - u64::from(start.weekday().days_since(ws))));
            let month = first_of_month(date).checked_add_months(Months::new(1));
            week.zip(month).map(|(w, m)| w.min(m))
        }
        Level::Day | Level::Hour | Level::Minute => start.succ_opt(),
    };
    next.unwrap_or(start)
}

/// Start of the unit holding `t`.
pub fn floor(t: i64, level: Level, ws: Weekday) -> i64 {
    match level {
        // Offsets are whole minutes.
        Level::Minute => t.div_euclid(60) * 60,
        Level::Hour => local(t).map_or(t, |at| t - i64::from(at.minute()) * 60 - i64::from(at.second())),
        _ => local(t).map_or(t, |at| start_of_day(unit_start(at.date_naive(), level, ws))),
    }
}

/// Start of the unit after the one holding `t` (always later than `t`).
pub fn next(t: i64, level: Level, ws: Weekday) -> i64 {
    let start = match level {
        Level::Minute => floor(t, level, ws) + 60,
        Level::Hour => floor(t, level, ws) + 3600,
        _ => local(t).map_or(t + 86_400, |at| start_of_day(unit_next(at.date_naive(), level, ws))),
    };
    if start > t { start } else { t + 1 }
}

/// How a label names its unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// A tick of the axis, as short as the coarser row allows: "2026", "March", "14", "15:00".
    Tick,
    /// The context row and the sticky edge label: "March 2026", a day in the user's date format.
    Context,
    /// A cluster's title: like the context, a week as its range of days.
    Period,
}

/// Writes the label of the unit of `level` starting at `start` into `out`.
pub fn label(start: i64, level: Level, style: Style, format: &DateFormat, ws: Weekday, out: &mut String) {
    out.clear();
    let Some(at) = local(start) else { return };
    let month = format.month_name(at.month0() as usize);
    let quarter = at.month0() / 3 + 1;
    let _ = match (level, style) {
        (Level::Decade, _) => write!(out, "{}", crate::tf!("timeline.decade", at.year())),
        (Level::Year, _) => write!(out, "{}", at.year()),
        (Level::Quarter, Style::Tick) => write!(out, "{}", crate::tf!("timeline.quarter_short", quarter)),
        (Level::Quarter, _) => write!(out, "{}", crate::tf!("timeline.quarter", quarter, at.year())),
        (Level::Month, Style::Tick) => write!(out, "{month}"),
        (Level::Month, _) => write!(out, "{month} {}", at.year()),
        (Level::Week | Level::Day, Style::Tick) => write!(out, "{}", at.day()),
        (Level::Week, Style::Period) => {
            let end = next(start, Level::Week, ws) - 1;
            let last = local(end).map_or(at.day(), |e| e.day());
            write!(out, "{}", crate::tf!("timeline.week", at.day(), last, month, at.year()))
        }
        (Level::Week | Level::Day, _) => {
            format.write_date(start, out);
            Ok(())
        }
        (Level::Hour, Style::Tick) => write!(out, "{:02}:00", at.hour()),
        (Level::Minute, Style::Tick) => write!(out, "{:02}:{:02}", at.hour(), at.minute()),
        (Level::Hour | Level::Minute, _) => {
            format.write_date(start, out);
            write!(out, " · {:02}:{:02}", at.hour(), at.minute())
        }
    };
}

/// Writes the length of the empty stretch `t0..t1` in words: "3 days", "2 months", "1 year 4 months".
pub fn duration(t0: i64, t1: i64, out: &mut String) {
    out.clear();
    let (Some(a), Some(b)) = (local(t0), local(t1.max(t0))) else { return };
    let mut months = (b.year() - a.year()) * 12 + b.month() as i32 - a.month() as i32;
    if (b.day(), b.time()) < (a.day(), a.time()) {
        months -= 1;
    }
    let seconds = t1 - t0;
    let text = if months >= 12 {
        let (years, rest) = (months / 12, months % 12);
        let y = crate::tn!("timeline.n_years", years);
        // Beyond ten years the months say nothing.
        if rest == 0 || years >= 10 { y } else { crate::tf!("timeline.pair", y, crate::tn!("timeline.n_months", rest)) }
    } else if months >= 1 {
        crate::tn!("timeline.n_months", months)
    } else if seconds >= 14 * 86_400 {
        crate::tn!("timeline.n_weeks", seconds / (7 * 86_400))
    } else if seconds >= 86_400 {
        crate::tn!("timeline.n_days", seconds / 86_400)
    } else if seconds >= 3600 {
        crate::tn!("timeline.n_hours", seconds / 3600)
    } else {
        crate::tn!("timeline.n_minutes", (seconds / 60).max(1))
    };
    out.push_str(&text);
}
