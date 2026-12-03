//! Local calendar days as plain numbers ([`Day`]: neighbors differ by one), the GitHub-style year grid they are
//! drawn in (one column per week, Monday first, one row per weekday) and the number of files changed on each day
//! ([`DayCounts`]) with the five color steps of the heatmap.

use chrono::{Datelike, NaiveDate};
use filemar_fs::time::Timestamp;
use std::collections::HashMap;

/// A local calendar day: days since 1 January of year 1 (chrono's `num_days_from_ce`, which makes that day 1).
pub(crate) type Day = i32;

/// The date of `day`.
pub(crate) fn date(day: Day) -> Option<NaiveDate> {
    NaiveDate::from_num_days_from_ce_opt(day)
}

/// The day of `date`.
pub(crate) fn of_date(date: NaiveDate) -> Day {
    date.num_days_from_ce()
}

/// The local day holding `t`.
pub(crate) fn of_time(t: Timestamp) -> Option<Day> {
    t.local().map(|at| of_date(at.date_naive()))
}

/// The start of local `day`: local midnight, or the first valid time after it where the clocks jump at midnight; UTC
/// midnight for a date the time zone cannot place. `None` where that is no time a [`Timestamp`] holds (the epoch).
pub(crate) fn start(day: Day) -> Option<Timestamp> {
    let d = date(day)?;
    filemar_fs::listing::local_day_start(d)
        .or_else(|| Timestamp::from_unix(d.and_hms_opt(0, 0, 0)?.and_utc().timestamp()))
}

/// The times of the local days `first..=last`. A bound that is no [`Timestamp`] ([`start`]) is left open.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DaySpan {
    from: Option<Timestamp>,
    to: Option<Timestamp>,
}

impl DaySpan {
    pub(crate) fn new(first: Day, last: Day) -> DaySpan {
        DaySpan { from: start(first), to: start(last + 1) }
    }

    /// Whether `t` is known and lies in the span.
    pub(crate) fn contains(self, t: Option<Timestamp>) -> bool {
        t.is_some_and(|t| self.from.is_none_or(|from| from <= t) && self.to.is_none_or(|to| t < to))
    }
}

/// The weekday of `day`, Monday 0 to Sunday 6 (day 1, 1 January of year 1, was a Monday).
pub(crate) fn weekday(day: Day) -> u32 {
    (day - 1).rem_euclid(7) as u32
}

/// The year of `day`.
pub(crate) fn year(day: Day) -> i32 {
    date(day).map_or(0, |d| d.year())
}

/// The first and the last day of `year`.
pub(crate) fn year_span(year: i32) -> (Day, Day) {
    let first = NaiveDate::from_ymd_opt(year, 1, 1).map_or(0, of_date);
    let last = NaiveDate::from_ymd_opt(year, 12, 31).map_or(first, of_date);
    (first, last)
}

/// The first and the last day of the month holding `day`.
pub(crate) fn month_span(day: Day) -> (Day, Day) {
    let Some(d) = date(day) else { return (day, day) };
    let first = d.with_day(1).map_or(day, of_date);
    let (y, m) = if d.month() == 12 { (d.year() + 1, 1) } else { (d.year(), d.month() + 1) };
    let next = NaiveDate::from_ymd_opt(y, m, 1).map_or(day + 1, of_date);
    (first, next - 1)
}

/// The day one month before or after `day` (the same day of the month where it exists, else the month's last day).
pub(crate) fn add_months(day: Day, months: i32) -> Day {
    let Some(d) = date(day) else { return day };
    let m0 = d.year() * 12 + d.month0() as i32 + months;
    let (y, m) = (m0.div_euclid(12), m0.rem_euclid(12) as u32 + 1);
    let Some(first) = NaiveDate::from_ymd_opt(y, m, 1) else { return day };
    let last = month_span(of_date(first)).1;
    (of_date(first) + d.day() as i32 - 1).min(last)
}

/// The Monday on or before 1 January of `year`: column 0 of the year's grid.
fn grid_start(year: i32) -> Day {
    let first = year_span(year).0;
    first - weekday(first) as i32
}

/// The year, column (week) and row (weekday, Monday 0) of `day` in its year's grid.
pub(crate) fn cell(day: Day) -> (i32, u32, u32) {
    let y = year(day);
    (y, ((day - grid_start(y)) / 7) as u32, weekday(day))
}

/// The number of columns (weeks) of `year`'s grid: 53 or 54.
pub(crate) fn weeks(year: i32) -> u32 {
    cell(year_span(year).1).1 + 1
}

/// The day in `year`'s grid at `column` and `row`, if it lies in that year.
pub(crate) fn day_at(year: i32, column: u32, row: u32) -> Option<Day> {
    let day = grid_start(year) + (column * 7 + row) as i32;
    let (first, last) = year_span(year);
    (first..=last).contains(&day).then_some(day)
}

/// The day of the local time `t`, cached by quarter hour: local days start at a quarter hour in every time zone
/// of our time (offsets and clock changes are whole quarter hours), so every time of one quarter hour lies on the
/// same day, and files changed close together need no time zone lookup.
#[derive(Default)]
pub(crate) struct DayCache {
    quarters: HashMap<i64, Day>,
    last: Option<(i64, Day)>,
}

impl DayCache {
    const QUARTER: i64 = 15 * 60;
    /// Quarter hours kept at most (about 6 MB); the cache starts over beyond.
    const MAX: usize = 1 << 18;

    pub(super) fn day(&mut self, t: Timestamp) -> Option<Day> {
        let q = t.unix().div_euclid(Self::QUARTER);
        if let Some((last, day)) = self.last
            && last == q
        {
            return Some(day);
        }
        let day = match self.quarters.get(&q) {
            Some(&day) => day,
            None => {
                let day = of_time(t)?;
                if self.quarters.len() >= Self::MAX {
                    self.quarters.clear();
                }
                self.quarters.insert(q, day);
                day
            }
        };
        self.last = Some((q, day));
        Some(day)
    }
}

/// Files changed on one day and their bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DayCount {
    pub day: Day,
    pub files: u32,
    pub bytes: u64,
}

/// The days with files, in order, the years they lie in (newest first) and the thresholds of the color steps.
#[derive(Clone, Debug, Default)]
pub(crate) struct DayCounts {
    days: Vec<DayCount>,
    years: Vec<i32>,
    /// A day with more files than `steps[k]` is at least step `k + 2`; any day with files is step 1.
    steps: [u32; 4],
}

impl DayCounts {
    /// The counts of `map` (day → files, bytes).
    pub(crate) fn new(map: HashMap<Day, (u32, u64)>) -> DayCounts {
        let mut days: Vec<DayCount> =
            map.into_iter().map(|(day, (files, bytes))| DayCount { day, files, bytes }).collect();
        days.sort_unstable_by_key(|d| d.day);
        let mut years: Vec<i32> = days.iter().map(|d| year(d.day)).collect();
        years.dedup();
        years.reverse();
        // The steps split the days with files into fifths by their counts.
        let mut counts: Vec<u32> = days.iter().map(|d| d.files).collect();
        counts.sort_unstable();
        let mut steps = [0; 4];
        if !counts.is_empty() {
            for (k, step) in steps.iter_mut().enumerate() {
                *step = counts[(counts.len() * (k + 1) / 5).min(counts.len() - 1)];
            }
        }
        DayCounts { days, years, steps }
    }

    /// The counts of `day` (zero where nothing changed).
    pub(crate) fn get(&self, day: Day) -> DayCount {
        match self.days.binary_search_by_key(&day, |d| d.day) {
            Ok(i) => self.days[i],
            Err(_) => DayCount { day, ..DayCount::default() },
        }
    }

    /// The color step of a day with `files` files: 0 for none, 1 to 5 by the fifths of all days with files.
    pub(crate) fn level(&self, files: u32) -> u8 {
        if files == 0 {
            return 0;
        }
        1 + self.steps.iter().filter(|&&s| files > s).count() as u8
    }

    /// The years holding days with files, newest first.
    pub(crate) fn years(&self) -> &[i32] {
        &self.years
    }

    /// The first and the last day with files.
    pub(crate) fn bounds(&self) -> Option<(Day, Day)> {
        Some((self.days.first()?.day, self.days.last()?.day))
    }

    /// The files and bytes of the days `from..=to`.
    pub(crate) fn sum(&self, from: Day, to: Day) -> (u64, u64) {
        let start = self.days.partition_point(|d| d.day < from);
        let days = self.days[start..].iter().take_while(|d| d.day <= to);
        days.fold((0, 0), |(f, b), d| (f + u64::from(d.files), b + d.bytes))
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.days.is_empty()
    }
}
