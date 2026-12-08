//! Local calendar days ([`Day`]: neighbors differ by one), stretches of them ([`DayRange`]) with the times they
//! hold ([`DaySpan`]), and the GitHub-style grid a [`Year`] is drawn in: one column per week, Monday first, one row
//! per weekday ([`CellPos`]).

use chrono::{Datelike, NaiveDate};
use filemar_fs::time::Timestamp;
use std::collections::HashMap;

/// Weekdays: the rows of a year's grid.
pub(crate) const WEEKDAYS: u32 = 7;

/// A local calendar day, counted from 1 January of year 1 (chrono's `num_days_from_ce`, which makes that day 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Day(i32);

impl Day {
    pub(crate) fn of_date(date: NaiveDate) -> Day {
        Day(date.num_days_from_ce())
    }

    /// The local day holding `t`.
    pub(crate) fn of_time(t: Timestamp) -> Option<Day> {
        t.local().map(|at| Day::of_date(at.date_naive()))
    }

    /// The local day it is now; `None` where the clock shows no time the time zone can place.
    pub(crate) fn today() -> Option<Day> {
        Day::of_time(Timestamp::now())
    }

    pub(crate) fn date(self) -> Option<NaiveDate> {
        NaiveDate::from_num_days_from_ce_opt(self.0)
    }

    /// The day's number: different for every day.
    pub(crate) fn number(self) -> i32 {
        self.0
    }

    /// The start of the day: local midnight, or the first valid time after it where the clocks jump at midnight; UTC
    /// midnight for a date the time zone cannot place. `None` where that is no time a [`Timestamp`] holds (the epoch).
    pub(crate) fn start(self) -> Option<Timestamp> {
        let d = self.date()?;
        filemar_fs::listing::local_day_start(d)
            .or_else(|| Timestamp::from_unix(d.and_hms_opt(0, 0, 0)?.and_utc().timestamp()))
    }

    /// The day `days` days later (earlier for a negative number).
    pub(crate) fn plus(self, days: i32) -> Day {
        Day(self.0.saturating_add(days))
    }

    /// The day one or more months later (earlier for a negative number): the same day of the month where it
    /// exists, else the month's last day.
    pub(crate) fn plus_months(self, months: i32) -> Day {
        let Some(d) = self.date() else { return self };
        let m0 = d.year() * 12 + d.month0() as i32 + months;
        let (y, m) = (m0.div_euclid(12), m0.rem_euclid(12) as u32 + 1);
        let Some(first) = NaiveDate::from_ymd_opt(y, m, 1).map(Day::of_date) else { return self };
        first.plus(d.day() as i32 - 1).min(first.month().last())
    }

    /// The weekday, Monday 0 to Sunday 6 (day 1, 1 January of year 1, was a Monday).
    fn weekday(self) -> u32 {
        (self.0 - 1).rem_euclid(WEEKDAYS as i32) as u32
    }

    pub(crate) fn year(self) -> Year {
        Year(self.date().map_or(0, |d| d.year()))
    }

    /// The days of the month holding the day.
    pub(crate) fn month(self) -> DayRange {
        let Some(d) = self.date() else { return DayRange::single(self) };
        let first = d.with_day(1).map_or(self, Day::of_date);
        let (y, m) = if d.month() == 12 { (d.year() + 1, 1) } else { (d.year(), d.month() + 1) };
        let next = NaiveDate::from_ymd_opt(y, m, 1).map_or(self.plus(1), Day::of_date);
        DayRange::new(first, next.plus(-1))
    }

    /// Where the day's square is in its year's grid.
    pub(crate) fn cell(self) -> CellPos {
        let year = self.year();
        CellPos { year, column: ((self.0 - year.grid_start().0) / WEEKDAYS as i32) as u32, row: self.weekday() }
    }
}

/// A square of a year's grid: the column (week) and the row (weekday, Monday 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CellPos {
    pub(crate) year: Year,
    pub(crate) column: u32,
    pub(crate) row: u32,
}

/// A calendar year.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Year(i32);

impl Year {
    /// The year as it is written.
    pub(crate) fn number(self) -> i32 {
        self.0
    }

    /// The first day of month `m0` (0 = January).
    pub(crate) fn month_start(self, m0: u32) -> Option<Day> {
        NaiveDate::from_ymd_opt(self.0, m0 + 1, 1).map(Day::of_date)
    }

    /// The year's days.
    pub(crate) fn days(self) -> DayRange {
        let first = NaiveDate::from_ymd_opt(self.0, 1, 1).map_or(Day(0), Day::of_date);
        let last = NaiveDate::from_ymd_opt(self.0, 12, 31).map_or(first, Day::of_date);
        DayRange::new(first, last)
    }

    /// The Monday on or before 1 January: column 0 of the year's grid.
    fn grid_start(self) -> Day {
        let first = self.days().first();
        first.plus(-(first.weekday() as i32))
    }

    /// The number of columns (weeks) of the year's grid: 53 or 54.
    pub(crate) fn weeks(self) -> u32 {
        self.days().last().cell().column + 1
    }

    /// The day in the year's grid at `column` and `row`, if it lies in the year.
    pub(crate) fn day_at(self, column: u32, row: u32) -> Option<Day> {
        let day = self.grid_start().plus((column * WEEKDAYS + row) as i32);
        self.days().contains(day).then_some(day)
    }

    /// The days of the week in `column` that lie in the year.
    pub(crate) fn week(self, column: u32) -> Option<DayRange> {
        let first = (0..WEEKDAYS).find_map(|row| self.day_at(column, row))?;
        let last = (0..WEEKDAYS).rev().find_map(|row| self.day_at(column, row))?;
        Some(DayRange::new(first, last))
    }
}

/// A stretch of days: a first and a last one, both in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DayRange {
    first: Day,
    last: Day,
}

impl DayRange {
    /// The days from `a` to `b`, in any order.
    pub(crate) fn new(a: Day, b: Day) -> DayRange {
        DayRange { first: a.min(b), last: a.max(b) }
    }

    pub(crate) fn single(day: Day) -> DayRange {
        DayRange { first: day, last: day }
    }

    pub(crate) fn first(self) -> Day {
        self.first
    }

    pub(crate) fn last(self) -> Day {
        self.last
    }

    pub(crate) fn contains(self, day: Day) -> bool {
        (self.first..=self.last).contains(&day)
    }

    /// The range grown to hold `day` too.
    pub(crate) fn with(self, day: Day) -> DayRange {
        DayRange { first: self.first.min(day), last: self.last.max(day) }
    }

    /// The times the days hold.
    pub(crate) fn times(self) -> DaySpan {
        DaySpan { from: self.first.start(), to: self.last.plus(1).start() }
    }
}

/// The times of a [`DayRange`]. A bound that is no [`Timestamp`] ([`Day::start`]) is left open.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DaySpan {
    from: Option<Timestamp>,
    to: Option<Timestamp>,
}

impl DaySpan {
    /// Whether `t` is known and lies in the span.
    pub(crate) fn contains(self, t: Option<Timestamp>) -> bool {
        t.is_some_and(|t| self.from.is_none_or(|from| from <= t) && self.to.is_none_or(|to| t < to))
    }
}

/// A quarter hour of the clock, counted from the epoch, and the local day it lies on.
#[derive(Clone, Copy)]
struct QuarterDay {
    quarter: i64,
    day: Day,
}

/// The day of a local time, cached by quarter hour: local days start at a quarter hour in every time zone
/// of our time (offsets and clock changes are whole quarter hours), so every time of one quarter hour lies on the
/// same day, and files changed close together need no time zone lookup.
#[derive(Default)]
pub(super) struct DayCache {
    quarters: HashMap<i64, Day>,
    last: Option<QuarterDay>,
}

impl DayCache {
    const QUARTER: i64 = 15 * 60;
    /// Quarter hours kept at most (about 6 MB); the cache starts over beyond.
    const MAX: usize = 1 << 18;

    pub(super) fn day(&mut self, t: Timestamp) -> Option<Day> {
        let quarter = t.unix().div_euclid(Self::QUARTER);
        if let Some(last) = self.last
            && last.quarter == quarter
        {
            return Some(last.day);
        }
        let day = match self.quarters.get(&quarter) {
            Some(&day) => day,
            None => {
                let day = Day::of_time(t)?;
                if self.quarters.len() >= Self::MAX {
                    self.quarters.clear();
                }
                self.quarters.insert(quarter, day);
                day
            }
        };
        self.last = Some(QuarterDay { quarter, day });
        Some(day)
    }
}
