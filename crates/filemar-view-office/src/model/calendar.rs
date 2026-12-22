//! The paper calendar on the pinboard: its four sheets ([`CalendarSheet`]), the one that hangs there with the day it
//! shows ([`Page`]), and the path to it ([`Step`]).

use super::working_hours::WorkingHours;
use filemar_fs::day::{Day, DayRange, WEEKDAYS};
use serde::{Deserialize, Serialize};

/// The calendar's sheets, from the closest look to the widest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CalendarSheet {
    /// One day with its hours.
    Day,
    /// The week before, the current one and the next one.
    #[default]
    Weeks,
    /// Three months, the current one in the middle.
    Months,
    Year,
}

impl CalendarSheet {
    pub const ALL: [CalendarSheet; 4] =
        [CalendarSheet::Day, CalendarSheet::Weeks, CalendarSheet::Months, CalendarSheet::Year];
}

/// Whether the calendar has room for the days the user does not work.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FreeDays {
    #[default]
    Shown,
    Folded,
}

impl FreeDays {
    #[must_use]
    pub fn switched(self) -> FreeDays {
        match self {
            FreeDays::Shown => FreeDays::Folded,
            FreeDays::Folded => FreeDays::Shown,
        }
    }
}

/// Where paging goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paging {
    Back,
    On,
}

impl Paging {
    fn sign(self) -> i32 {
        match self {
            Paging::Back => -1,
            Paging::On => 1,
        }
    }
}

/// The sheet that hangs on the board, and the day it is turned to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Page {
    pub sheet: CalendarSheet,
    pub at: Day,
}

/// A step of the path to a page: the year, the month, the week, the day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Year(Day),
    Month(Day),
    Week(Day),
    Day(Day),
}

impl Step {
    /// The page the step stands for.
    pub fn page(self) -> Page {
        match self {
            Step::Year(at) => Page { sheet: CalendarSheet::Year, at },
            Step::Month(at) => Page { sheet: CalendarSheet::Months, at },
            Step::Week(at) => Page { sheet: CalendarSheet::Weeks, at },
            Step::Day(at) => Page { sheet: CalendarSheet::Day, at },
        }
    }
}

impl Page {
    /// Months the sheet for three of them shows, and those of a year.
    const MONTHS: i32 = 3;
    const YEAR_MONTHS: i32 = 12;

    /// The page before or after this one. Folded free days are skipped by the sheet of a single day.
    #[must_use]
    pub fn turned(self, paging: Paging, hours: &WorkingHours, free_days: FreeDays) -> Page {
        let sign = paging.sign();
        let at = match self.sheet {
            CalendarSheet::Day => {
                let next = self.at.plus(sign);
                match free_days {
                    FreeDays::Shown => next,
                    FreeDays::Folded => (0..WEEKDAYS as i32)
                        .map(|days| next.plus(sign * days))
                        .find(|day| hours.is_work_weekday(day.weekday()))
                        .unwrap_or(next),
                }
            }
            CalendarSheet::Weeks => self.at.plus(sign * WEEKDAYS as i32),
            CalendarSheet::Months => self.at.plus_months(sign),
            CalendarSheet::Year => self.at.plus_months(sign * Self::YEAR_MONTHS),
        };
        Page { at, ..self }
    }

    /// The way to this page, from the year down to it.
    pub fn path(self) -> Vec<Step> {
        let at = self.at;
        let steps = [Step::Year(at), Step::Month(at), Step::Week(at), Step::Day(at)];
        let long = match self.sheet {
            CalendarSheet::Year => 1,
            CalendarSheet::Months => 2,
            CalendarSheet::Weeks => 3,
            CalendarSheet::Day => 4,
        };
        steps[..long].to_vec()
    }

    /// The three weeks around the page's day, the one with it in the middle.
    pub fn weeks(self, hours: &WorkingHours) -> [DayRange; 3] {
        [-1, 0, 1].map(|weeks| hours.week_of(self.at.plus(weeks * WEEKDAYS as i32)))
    }

    /// The months on the sheet: three around the page's day, or those of its year.
    pub fn months(self) -> Vec<DayRange> {
        match self.sheet {
            CalendarSheet::Year => {
                (0..Self::YEAR_MONTHS).map(|m| self.at.year().days().first().plus_months(m).month()).collect()
            }
            CalendarSheet::Day | CalendarSheet::Weeks | CalendarSheet::Months => {
                let first = self.at.month().first();
                (0..Self::MONTHS).map(|m| first.plus_months(m - 1).month()).collect()
            }
        }
    }
}
