//! The GitHub-style grid a [`Year`] is drawn in ([`YearGrid`]): one column per week, Monday first, one row per weekday
//! ([`CellPos`]).

use chrono::Weekday;
use filemar_fs::day::{Day, DayRange, WEEKDAYS, Year};

/// A square of a year's grid: the column (week) and the row (weekday, Monday 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CellPos {
    pub(crate) year: Year,
    pub(crate) column: u32,
    pub(crate) row: u32,
}

impl CellPos {
    /// Where the square of `day` is in its year's grid.
    pub(crate) fn of(day: Day) -> CellPos {
        let year = day.year();
        let column = day.days_since(YearGrid(year).start()) as u32 / WEEKDAYS;
        CellPos { year, column, row: day.weekday().num_days_from_monday() }
    }
}

/// The grid of a year's days.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct YearGrid(pub(crate) Year);

impl YearGrid {
    /// The Monday on or before 1 January: column 0 of the grid.
    fn start(self) -> Day {
        self.0.days().first().week(Weekday::Mon).first()
    }

    /// The number of columns (weeks) of the grid: 53 or 54.
    pub(crate) fn weeks(self) -> u32 {
        CellPos::of(self.0.days().last()).column + 1
    }

    /// The day in the grid at `column` and `row`, if it lies in the year.
    pub(crate) fn day_at(self, column: u32, row: u32) -> Option<Day> {
        let day = self.start().plus((column * WEEKDAYS + row) as i32);
        self.0.days().contains(day).then_some(day)
    }

    /// The days of the week in `column` that lie in the year.
    pub(crate) fn week(self, column: u32) -> Option<DayRange> {
        let first = (0..WEEKDAYS).find_map(|row| self.day_at(column, row))?;
        let last = (0..WEEKDAYS).rev().find_map(|row| self.day_at(column, row))?;
        Some(DayRange::new(first, last))
    }
}
