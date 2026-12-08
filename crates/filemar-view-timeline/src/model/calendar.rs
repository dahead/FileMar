//! Local calendar boundaries of the time units: where the year, month, day or hour holding a time starts, where the
//! next one starts, what its label is, and whether it is a time of rest (a weekend day, a night hour). Days start
//! at local midnight (or the first valid time after it where the clocks jump at midnight); an hour skipped by a
//! clock change is no boundary.

use super::axis_time::{AxisTime, LabelRow, TimeSpan};
use super::unit::TimeUnit;
use chrono::{Datelike, Local, NaiveDate, NaiveTime, Timelike, Weekday};
use filemar_fs::listing::{DateFormat, day_start};
use std::fmt::Write;

/// Start of the local day `date`, falling back to UTC midnight for a date the time zone cannot place (and for the
/// epoch, which `day_start` cannot return).
fn start_of_day(date: NaiveDate) -> AxisTime {
    day_start(&Local, date)
        .map_or_else(|| AxisTime::from_secs(date.and_time(NaiveTime::MIN).and_utc().timestamp()), AxisTime::from)
}

/// Start of the unit holding `t`.
pub(crate) fn floor(t: AxisTime, unit: TimeUnit) -> AxisTime {
    let Some(at) = t.local() else { return t };
    let date = at.date_naive();
    match unit {
        TimeUnit::Years => NaiveDate::from_ymd_opt(date.year(), 1, 1).map_or(t, start_of_day),
        TimeUnit::Months => NaiveDate::from_ymd_opt(date.year(), date.month(), 1).map_or(t, start_of_day),
        TimeUnit::Days => start_of_day(date),
        // Hours are whole hours of the clock: offsets that are not whole hours keep their minutes.
        TimeUnit::Hours => t.add_secs(-(i64::from(at.minute()) * 60 + i64::from(at.second()))),
    }
}

/// Start of the unit after the one holding `t`.
pub(crate) fn next(t: AxisTime, unit: TimeUnit) -> AxisTime {
    let Some(at) = t.local() else { return t.add_secs(unit.seconds() as i64) };
    let date = at.date_naive();
    let start = match unit {
        TimeUnit::Years => NaiveDate::from_ymd_opt(date.year() + 1, 1, 1).map(start_of_day),
        TimeUnit::Months => {
            let (y, m) = if date.month() == 12 { (date.year() + 1, 1) } else { (date.year(), date.month() + 1) };
            NaiveDate::from_ymd_opt(y, m, 1).map(start_of_day)
        }
        TimeUnit::Days => date.succ_opt().map(start_of_day),
        TimeUnit::Hours => Some(floor(t, TimeUnit::Hours).add_secs(3600)),
    };
    // A boundary always moves forward, whatever the time zone does.
    start.filter(|&s| s > t).unwrap_or(t.add_secs(1))
}

/// The unit starting at `start`, up to the start of the next one.
pub(crate) fn span(start: AxisTime, unit: TimeUnit) -> TimeSpan {
    TimeSpan { start, end: next(start, unit) }
}

/// Night hours of the clock: from this hour on, and before that one.
const NIGHT_FROM: u32 = 22;
const NIGHT_UNTIL: u32 = 6;

/// Whether the unit starting at `start` is a time of rest: a Saturday or a Sunday among days, a night hour (22:00
/// to 6:00) among hours; years and months never are.
pub(crate) fn is_rest(start: AxisTime, unit: TimeUnit) -> bool {
    let at = match unit {
        TimeUnit::Years | TimeUnit::Months => return false,
        TimeUnit::Days | TimeUnit::Hours => start.local(),
    };
    let Some(at) = at else { return false };
    match unit {
        TimeUnit::Days => matches!(at.weekday(), Weekday::Sat | Weekday::Sun),
        _ => at.hour() >= NIGHT_FROM || at.hour() < NIGHT_UNTIL,
    }
}

/// The number of units `first..=last` touches, counted up to `cap`.
pub(crate) fn count(first: AxisTime, last: AxisTime, unit: TimeUnit, cap: usize) -> usize {
    if last < first {
        return 0;
    }
    // Hours are uniform: no walk over thousands of them.
    if unit == TimeUnit::Hours {
        let n = (floor(last, unit).secs() - floor(first, unit).secs()) / 3600 + 1;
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

/// Writes the label of the unit starting at `start` into `out`: "2026", "March", "14", "15:00". A label of the
/// major row names the whole unit: "March 2026", or a day in the user's date format.
pub(crate) fn label(start: AxisTime, unit: TimeUnit, row: LabelRow, format: &DateFormat, out: &mut String) {
    out.clear();
    let Some(at) = start.local() else { return };
    let month = format.month_name(at.month0() as usize);
    let _ = match (unit, row) {
        (TimeUnit::Years, _) => write!(out, "{}", at.year()),
        (TimeUnit::Months, LabelRow::Minor) => write!(out, "{month}"),
        (TimeUnit::Months, LabelRow::Major) => write!(out, "{month} {}", at.year()),
        (TimeUnit::Days, LabelRow::Minor) => write!(out, "{}", at.day()),
        (TimeUnit::Days, LabelRow::Major) => {
            format.write_date(start.timestamp(), out);
            Ok(())
        }
        (TimeUnit::Hours, _) => write!(out, "{:02}:00", at.hour()),
    };
}
