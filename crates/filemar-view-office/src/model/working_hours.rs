//! `WorkingHours`: on which days and at what times the user works.

use super::clock::{ClockTime, TimeSlot};
use chrono::Weekday;
use filemar_fs::day::{Day, DayRange, WEEKDAYS};
use std::collections::BTreeSet;

/// What a weekday is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkDay {
    Free,
    /// The time the user works.
    Working(TimeSlot),
}

/// The user's working week, the day it starts on, and single days off.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkingHours {
    /// Monday first.
    week: [WorkDay; WEEKDAYS as usize],
    first_day: Weekday,
    days_off: BTreeSet<Day>,
}

impl Default for WorkingHours {
    /// Monday to Friday, shorter on Friday; the week starts on Monday.
    fn default() -> Self {
        const LONG: WorkDay = WorkDay::Working(TimeSlot::between_hours(8, 17));
        const SHORT: WorkDay = WorkDay::Working(TimeSlot::between_hours(8, 14));
        WorkingHours {
            week: [LONG, LONG, LONG, LONG, SHORT, WorkDay::Free, WorkDay::Free],
            first_day: Weekday::Mon,
            days_off: BTreeSet::new(),
        }
    }
}

impl WorkingHours {
    /// When a day without working time starts, for what needs a time on it.
    const FREE_DAY_START: ClockTime = ClockTime::full_hour(9);

    pub fn weekday(&self, weekday: Weekday) -> WorkDay {
        self.week[weekday.num_days_from_monday() as usize]
    }

    pub fn set_weekday(&mut self, weekday: Weekday, day: WorkDay) {
        self.week[weekday.num_days_from_monday() as usize] = day;
    }

    /// The day the week starts on.
    pub fn first_day(&self) -> Weekday {
        self.first_day
    }

    pub fn set_first_day(&mut self, first: Weekday) {
        self.first_day = first;
    }

    /// The week holding `day`.
    pub fn week_of(&self, day: Day) -> DayRange {
        day.week(self.first_day)
    }

    /// The single days off, the earliest first.
    pub fn days_off(&self) -> impl Iterator<Item = Day> {
        self.days_off.iter().copied()
    }

    /// Takes `day` off; returns whether it was not off already.
    pub fn take_off(&mut self, day: Day) -> bool {
        self.days_off.insert(day)
    }

    /// Makes `day` what its weekday is again; returns whether it was off.
    pub fn work_again(&mut self, day: Day) -> bool {
        self.days_off.remove(&day)
    }

    /// What `day` is: free when it is a day off, else what its weekday is.
    pub fn on(&self, day: Day) -> WorkDay {
        if self.days_off.contains(&day) { WorkDay::Free } else { self.weekday(day.weekday()) }
    }

    /// When `day` starts for the user: with their work, on a free day at 9:00.
    pub fn start_of(&self, day: Day) -> ClockTime {
        match self.on(day) {
            WorkDay::Free => Self::FREE_DAY_START,
            WorkDay::Working(slot) => slot.start(),
        }
    }

    /// The next day after `day` the user works on; the very next day where a whole year has none.
    pub fn next_work_day(&self, day: Day) -> Day {
        const YEAR: i32 = 366;
        (1..=YEAR)
            .map(|days| day.plus(days))
            .find(|&next| matches!(self.on(next), WorkDay::Working(_)))
            .unwrap_or(day.plus(1))
    }
}
