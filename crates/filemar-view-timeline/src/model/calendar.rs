//! Local calendar boundaries of the time units: where the year, month, day or hour holding a time starts, where the
//! next one starts, what its label is, and whether it is a time of rest (a weekend day, a night hour). Days start
//! at local midnight (or the first valid time after it where the clocks jump at midnight); an hour skipped by a
//! clock change is no boundary.

use super::unit::TimeUnit;
use chrono::{DateTime, Datelike, Local, NaiveDate, TimeZone, Timelike, Weekday};
use filemar_fs::listing::{DateFormat, day_start};
use filemar_fs::time::Timestamp;
use std::fmt::Write;

/// The local time of `t`.
fn local(t: i64) -> Option<DateTime<Local>> {
    Local.timestamp_opt(t, 0).single().or_else(|| Local.timestamp_opt(t, 0).earliest())
}

/// Start of the local day `date`, falling back to UTC midnight for a date the time zone cannot place.
fn start_of_day(date: NaiveDate) -> i64 {
    day_start(&Local, date)
        .map_or_else(|| date.and_hms_opt(0, 0, 0).map_or(0, |d| d.and_utc().timestamp()), Timestamp::unix)
}

/// Start of the unit holding `t`.
pub(crate) fn floor(t: i64, unit: TimeUnit) -> i64 {
    let Some(at) = local(t) else { return t };
    let date = at.date_naive();
    match unit {
        TimeUnit::Years => NaiveDate::from_ymd_opt(date.year(), 1, 1).map_or(t, start_of_day),
        TimeUnit::Months => NaiveDate::from_ymd_opt(date.year(), date.month(), 1).map_or(t, start_of_day),
        TimeUnit::Days => start_of_day(date),
        // Hours are whole hours of the clock: offsets that are not whole hours keep their minutes.
        TimeUnit::Hours => t - i64::from(at.minute()) * 60 - i64::from(at.second()),
    }
}

/// Start of the unit after the one holding `t`.
pub(crate) fn next(t: i64, unit: TimeUnit) -> i64 {
    let Some(at) = local(t) else { return t + unit.seconds() as i64 };
    let date = at.date_naive();
    let start = match unit {
        TimeUnit::Years => NaiveDate::from_ymd_opt(date.year() + 1, 1, 1).map(start_of_day),
        TimeUnit::Months => {
            let (y, m) = if date.month() == 12 { (date.year() + 1, 1) } else { (date.year(), date.month() + 1) };
            NaiveDate::from_ymd_opt(y, m, 1).map(start_of_day)
        }
        TimeUnit::Days => date.succ_opt().map(start_of_day),
        TimeUnit::Hours => Some(floor(t, TimeUnit::Hours) + 3600),
    };
    // A boundary always moves forward, whatever the time zone does.
    start.filter(|&s| s > t).unwrap_or(t + 1)
}

/// Night hours of the clock: from this hour on, and before that one.
const NIGHT_FROM: u32 = 22;
const NIGHT_UNTIL: u32 = 6;

/// Whether the unit starting at `start` is a time of rest: a Saturday or a Sunday among days, a night hour (22:00
/// to 6:00) among hours; years and months never are.
pub(crate) fn is_rest(start: i64, unit: TimeUnit) -> bool {
    let at = match unit {
        TimeUnit::Years | TimeUnit::Months => return false,
        TimeUnit::Days | TimeUnit::Hours => local(start),
    };
    let Some(at) = at else { return false };
    match unit {
        TimeUnit::Days => matches!(at.weekday(), Weekday::Sat | Weekday::Sun),
        _ => at.hour() >= NIGHT_FROM || at.hour() < NIGHT_UNTIL,
    }
}

/// The number of units `first..=last` touches, counted up to `cap`.
pub(crate) fn count(first: i64, last: i64, unit: TimeUnit, cap: usize) -> usize {
    if last < first {
        return 0;
    }
    // Hours are uniform: no walk over thousands of them.
    if unit == TimeUnit::Hours {
        let n = (floor(last, unit) - floor(first, unit)) / 3600 + 1;
        return (n.max(1) as usize).min(cap);
    }
    let mut n = 1;
    let mut t = next(first, unit);
    while t <= last && n < cap {
        n += 1;
        t = next(t, unit);
    }
    n
}

/// Writes the label of the unit starting at `start` into `out`: "2026", "March", "14", "15:00". A `major` label
/// stands in the context row above a finer unit and names the whole unit: "March 2026", or a day in the user's
/// date format.
pub(crate) fn label(start: i64, unit: TimeUnit, major: bool, format: &DateFormat, out: &mut String) {
    out.clear();
    let Some(at) = local(start) else { return };
    let month = format.month_name(at.month0() as usize);
    let _ = match (unit, major) {
        (TimeUnit::Years, _) => write!(out, "{}", at.year()),
        (TimeUnit::Months, false) => write!(out, "{month}"),
        (TimeUnit::Months, true) => write!(out, "{month} {}", at.year()),
        (TimeUnit::Days, false) => write!(out, "{}", at.day()),
        (TimeUnit::Days, true) => {
            format.write_date(Timestamp::from_unix(start), out);
            Ok(())
        }
        (TimeUnit::Hours, _) => write!(out, "{:02}:00", at.hour()),
    };
}
