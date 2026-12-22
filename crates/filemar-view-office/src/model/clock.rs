//! Times of a day: a [`ClockTime`] in whole minutes and a [`TimeSlot`] from one to another.

use chrono::{Local, NaiveTime, TimeDelta, TimeZone};
use filemar_fs::day::Day;
use filemar_fs::time::Timestamp;
use std::fmt;
use std::num::NonZeroU16;
use std::time::Duration;

const MINUTES_PER_HOUR: u16 = 60;
const MINUTES_PER_DAY: u16 = 24 * MINUTES_PER_HOUR;

/// A time a clock shows, in whole minutes since midnight: 0:00 to 23:59.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClockTime(u16);

impl ClockTime {
    /// The time `hour`:`minute`; `None` where no clock shows it.
    pub fn new(hour: u16, minute: u16) -> Option<ClockTime> {
        (hour < MINUTES_PER_DAY / MINUTES_PER_HOUR && minute < MINUTES_PER_HOUR)
            .then_some(ClockTime(hour * MINUTES_PER_HOUR + minute))
    }

    /// The full hour `hour`; for constants only, as it does not compile for an hour that is none.
    pub(super) const fn full_hour(hour: u16) -> ClockTime {
        assert!(hour < MINUTES_PER_DAY / MINUTES_PER_HOUR);
        ClockTime(hour * MINUTES_PER_HOUR)
    }

    /// The minutes from this time to midnight, at least one.
    fn left_of_day(self) -> u16 {
        MINUTES_PER_DAY - self.0
    }

    pub fn hour(self) -> u16 {
        self.0 / MINUTES_PER_HOUR
    }

    pub fn minute(self) -> u16 {
        self.0 % MINUTES_PER_HOUR
    }

    /// Minutes since midnight.
    pub fn minutes(self) -> u16 {
        self.0
    }

    /// When the clock shows the time on `day` here: the first time where the clocks are set back over it, the next
    /// one there is where they jump over it. `None` where the time zone cannot place it.
    pub fn on(self, day: Day) -> Option<Timestamp> {
        const QUARTER: i32 = 15;
        let shown = day.date().and_time(NaiveTime::MIN) + TimeDelta::minutes(self.0.into());
        // Clocks jump by whole quarter hours, and never over a whole day.
        (0..i32::from(MINUTES_PER_DAY) / QUARTER)
            .find_map(|q| Local.from_local_datetime(&(shown + TimeDelta::minutes((QUARTER * q).into()))).earliest())
            .and_then(|t| Timestamp::from_unix(t.timestamp()))
    }
}

/// A stretch of one day, from a time on for some minutes, at most to midnight.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TimeSlot {
    start: ClockTime,
    minutes: NonZeroU16,
}

/// Why a stretch of time is no [`TimeSlot`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotError {
    /// It has no length.
    Empty,
    /// It goes on after midnight.
    PastMidnight,
}

impl fmt::Display for SlotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            SlotError::Empty => "the time has no length",
            SlotError::PastMidnight => "the time goes on after midnight",
        })
    }
}

impl std::error::Error for SlotError {}

impl TimeSlot {
    /// The slot from `start` on for `minutes`.
    pub fn new(start: ClockTime, minutes: u16) -> Result<TimeSlot, SlotError> {
        let minutes = NonZeroU16::new(minutes).ok_or(SlotError::Empty)?;
        if minutes.get() > start.left_of_day() {
            return Err(SlotError::PastMidnight);
        }
        Ok(TimeSlot { start, minutes })
    }

    /// The slot between two full hours; for constants only, as it does not compile for hours that are none.
    pub(super) const fn between_hours(from: u16, to: u16) -> TimeSlot {
        assert!(from < to && to <= MINUTES_PER_DAY / MINUTES_PER_HOUR);
        let minutes = NonZeroU16::new((to - from) * MINUTES_PER_HOUR).expect("`from` lies before `to`");
        TimeSlot { start: ClockTime::full_hour(from), minutes }
    }

    pub fn start(self) -> ClockTime {
        self.start
    }

    pub fn length(self) -> Duration {
        Duration::from_secs(60 * u64::from(self.minutes.get()))
    }

    /// Whether the clock time `time` lies in the slot; its end does not.
    pub fn contains(self, time: ClockTime) -> bool {
        time >= self.start && time.0 - self.start.0 < self.minutes.get()
    }

    /// The slot moved to `start`, with its length as far as the day has room for it.
    #[must_use]
    pub fn starting_at(self, start: ClockTime) -> TimeSlot {
        let left = NonZeroU16::new(start.left_of_day()).unwrap_or(NonZeroU16::MIN);
        TimeSlot { start, minutes: self.minutes.min(left) }
    }
}
