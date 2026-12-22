//! `Recurrence`: how often a task comes again.

use super::working_hours::WorkingHours;
use chrono::Datelike;
use filemar_fs::day::{Day, WEEKDAYS};
use serde::{Deserialize, Serialize};
use std::fmt;

/// A day of the month, 1 to 31.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub struct MonthDay(u32);

/// The number is no day of a month.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoMonthDay(u32);

impl fmt::Display for NoMonthDay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} is no day of a month", self.0)
    }
}

impl std::error::Error for NoMonthDay {}

impl TryFrom<u32> for MonthDay {
    type Error = NoMonthDay;

    fn try_from(day: u32) -> Result<MonthDay, NoMonthDay> {
        const LAST: u32 = 31;
        if (1..=LAST).contains(&day) { Ok(MonthDay(day)) } else { Err(NoMonthDay(day)) }
    }
}

impl From<MonthDay> for u32 {
    fn from(day: MonthDay) -> u32 {
        day.0
    }
}

impl MonthDay {
    pub fn of(day: Day) -> MonthDay {
        MonthDay(day.date().day())
    }

    /// This day in the month after the one holding `day`, or that month's last day where it is shorter.
    fn in_month_after(self, day: Day) -> Day {
        let month = day.plus_months(1).month();
        month.first().plus(self.0 as i32 - 1).min(month.last())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Recurrence {
    Daily,
    /// On every day the user works.
    WorkDays,
    /// On the same weekday.
    Weekly,
    /// On this day of the month: kept, so a task of the 31st goes back to it after a shorter month.
    Monthly(MonthDay),
}

impl Recurrence {
    /// The day a task planned for `day` comes again.
    pub fn next(self, day: Day, hours: &WorkingHours) -> Day {
        match self {
            Recurrence::Daily => day.plus(1),
            Recurrence::WorkDays => hours.next_work_day(day),
            Recurrence::Weekly => day.plus(WEEKDAYS as i32),
            Recurrence::Monthly(on) => on.in_month_after(day),
        }
    }

    /// The recurrence of a task the user moved to `day`.
    #[must_use]
    pub(super) fn moved_to(self, day: Day) -> Recurrence {
        match self {
            Recurrence::Monthly(_) => Recurrence::Monthly(MonthDay::of(day)),
            Recurrence::Daily | Recurrence::WorkDays | Recurrence::Weekly => self,
        }
    }
}
