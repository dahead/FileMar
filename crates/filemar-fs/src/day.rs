//! Local calendar days: a [`Day`] (neighbors differ by one), the [`Year`] it lies in and stretches of days
//! ([`DayRange`]) with the times they hold ([`DaySpan`]).

use crate::time::Timestamp;
use chrono::{Datelike, Days, NaiveDate, Weekday};

/// Days of a week.
pub const WEEKDAYS: u32 = 7;

/// A local calendar day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day(NaiveDate);

/// Stored as its date, `2026-12-22`.
impl serde::Serialize for Day {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(&self.0)
    }
}

impl<'de> serde::Deserialize<'de> for Day {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Day, D::Error> {
        String::deserialize(d)?.parse().map(Day).map_err(serde::de::Error::custom)
    }
}

impl Day {
    pub fn of_date(date: NaiveDate) -> Day {
        Day(date)
    }

    /// The local day holding `t`.
    pub fn of_time(t: Timestamp) -> Option<Day> {
        t.local().map(|at| Day(at.date_naive()))
    }

    /// The local day it is now; `None` where the clock shows no time the time zone can place.
    pub fn today() -> Option<Day> {
        Day::of_time(Timestamp::now())
    }

    pub fn date(self) -> NaiveDate {
        self.0
    }

    /// The day's number, counted from 1 January of year 1 (which is day 1): different for every day.
    pub fn number(self) -> i32 {
        self.0.num_days_from_ce()
    }

    /// The start of the day: local midnight, or the first valid time after it where the clocks jump at midnight; UTC
    /// midnight for a date the time zone cannot place. `None` where that is no time a [`Timestamp`] holds (the epoch).
    pub fn start(self) -> Option<Timestamp> {
        crate::listing::local_day_start(self.0)
            .or_else(|| Timestamp::from_unix(self.0.and_hms_opt(0, 0, 0)?.and_utc().timestamp()))
    }

    /// The day `days` days later (earlier for a negative number); the first or last day there is where that lies
    /// beyond it.
    #[must_use]
    pub fn plus(self, days: i32) -> Day {
        let distance = Days::new(u64::from(days.unsigned_abs()));
        Day(if days < 0 {
            self.0.checked_sub_days(distance).unwrap_or(NaiveDate::MIN)
        } else {
            self.0.checked_add_days(distance).unwrap_or(NaiveDate::MAX)
        })
    }

    /// How many days `self` lies after `earlier` (negative: before it).
    pub fn days_since(self, earlier: Day) -> i32 {
        self.number() - earlier.number()
    }

    /// The day one or more months later (earlier for a negative number): the same day of the month where it
    /// exists, else the month's last day.
    #[must_use]
    pub fn plus_months(self, months: i32) -> Day {
        let m0 = self.0.year() * 12 + self.0.month0() as i32 + months;
        let (y, m) = (m0.div_euclid(12), m0.rem_euclid(12) as u32 + 1);
        let Some(first) = NaiveDate::from_ymd_opt(y, m, 1).map(Day) else { return self };
        first.plus(self.0.day0() as i32).min(first.month().last())
    }

    pub fn weekday(self) -> Weekday {
        self.0.weekday()
    }

    pub fn year(self) -> Year {
        Year(self.0.year())
    }

    /// The days of the month holding the day.
    pub fn month(self) -> DayRange {
        let first = self.plus(-(self.0.day0() as i32));
        let (y, m) = if self.0.month() == 12 { (self.0.year() + 1, 1) } else { (self.0.year(), self.0.month() + 1) };
        let next = NaiveDate::from_ymd_opt(y, m, 1).map_or(self.plus(1), Day);
        DayRange::new(first, next.plus(-1))
    }

    /// The seven days of the week holding the day, in weeks that start on `first`.
    pub fn week(self, first: Weekday) -> DayRange {
        let start = self.plus(-(self.weekday().days_since(first) as i32));
        DayRange::new(start, start.plus(WEEKDAYS as i32 - 1))
    }
}

/// A calendar year.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Year(i32);

impl Year {
    /// The year as it is written.
    pub fn number(self) -> i32 {
        self.0
    }

    /// The first day of month `m0` (0 = January).
    pub fn month_start(self, m0: u32) -> Option<Day> {
        NaiveDate::from_ymd_opt(self.0, m0 + 1, 1).map(Day)
    }

    /// The year's days.
    pub fn days(self) -> DayRange {
        let first = NaiveDate::from_ymd_opt(self.0, 1, 1).unwrap_or(NaiveDate::MIN);
        let last = NaiveDate::from_ymd_opt(self.0, 12, 31).unwrap_or(NaiveDate::MAX);
        DayRange::new(Day(first), Day(last))
    }
}

/// A stretch of days: a first and a last one, both in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DayRange {
    first: Day,
    last: Day,
}

impl DayRange {
    /// The days from `a` to `b`, in any order.
    pub fn new(a: Day, b: Day) -> DayRange {
        DayRange { first: a.min(b), last: a.max(b) }
    }

    pub fn single(day: Day) -> DayRange {
        DayRange { first: day, last: day }
    }

    pub fn first(self) -> Day {
        self.first
    }

    pub fn last(self) -> Day {
        self.last
    }

    pub fn contains(self, day: Day) -> bool {
        (self.first..=self.last).contains(&day)
    }

    /// The range grown to hold `day` too.
    #[must_use]
    pub fn with(self, day: Day) -> DayRange {
        DayRange { first: self.first.min(day), last: self.last.max(day) }
    }

    /// The times the days hold.
    pub fn times(self) -> DaySpan {
        DaySpan { from: self.first.start(), to: self.last.plus(1).start() }
    }
}

/// The times of a [`DayRange`]. A bound that is no [`Timestamp`] ([`Day::start`]) is left open.
#[derive(Clone, Copy, Debug)]
pub struct DaySpan {
    from: Option<Timestamp>,
    to: Option<Timestamp>,
}

impl DaySpan {
    /// Whether `t` is known and lies in the span.
    pub fn contains(self, t: Option<Timestamp>) -> bool {
        t.is_some_and(|t| self.from.is_none_or(|from| from <= t) && self.to.is_none_or(|to| t < to))
    }
}
