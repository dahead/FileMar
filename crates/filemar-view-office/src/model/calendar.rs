//! The wall calendar: the three months it shows ([`Spread`]) and what the user chose on it ([`Period`]).

use super::working_hours::WorkingHours;
use filemar_fs::day::{Day, DayRange};

/// Where paging goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paging {
    Back,
    On,
}

impl Paging {
    pub fn sign(self) -> i32 {
        match self {
            Paging::Back => -1,
            Paging::On => 1,
        }
    }
}

/// What is chosen on the calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Period {
    Day(Day),
    /// The week this day lies in.
    Week(Day),
    /// The month this day lies in.
    Month(Day),
}

impl Period {
    pub fn days(self, hours: &WorkingHours) -> DayRange {
        match self {
            Period::Day(day) => DayRange::single(day),
            Period::Week(day) => hours.week_of(day),
            Period::Month(day) => day.month(),
        }
    }

    /// The day it is, or the one that stands for it.
    pub fn day(self) -> Day {
        match self {
            Period::Day(day) | Period::Week(day) | Period::Month(day) => day,
        }
    }
}

/// The three months the calendar shows: the one before, the middle one and the one after.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spread {
    /// The first day of the middle month.
    middle: Day,
}

impl Spread {
    /// The months around `day`.
    pub fn around(day: Day) -> Spread {
        Spread { middle: day.month().first() }
    }

    pub fn months(self) -> [DayRange; 3] {
        [-1, 0, 1].map(|months| self.middle.plus_months(months).month())
    }

    /// The spread one month on or back.
    #[must_use]
    pub fn turned(self, paging: Paging) -> Spread {
        Spread::around(self.middle.plus_months(paging.sign()))
    }

    pub fn shows(self, day: Day) -> bool {
        self.months().iter().any(|month| month.contains(day))
    }
}
