//! `Reminder`: when the user is reminded of a task.

use super::clock::ClockTime;
use filemar_fs::day::Day;
use filemar_fs::time::Timestamp;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reminder {
    /// When the task starts.
    AtStart,
    QuarterHourBefore,
    HourBefore,
    /// At the same time of the day before.
    DayBefore,
}

impl Reminder {
    /// When it reminds of what starts on `day` at `start`; `None` where the time zone cannot place that.
    pub fn time(self, day: Day, start: ClockTime) -> Option<Timestamp> {
        const MINUTE: Duration = Duration::from_secs(60);
        match self {
            Reminder::AtStart => start.on(day),
            Reminder::QuarterHourBefore => start.on(day)?.checked_sub(15 * MINUTE),
            Reminder::HourBefore => start.on(day)?.checked_sub(60 * MINUTE),
            Reminder::DayBefore => start.on(day.plus(-1)),
        }
    }
}
