//! Times of a day: a [`ClockTime`] in whole minutes and a [`TimeSlot`] from one to another.

use chrono::{DateTime, Local, NaiveTime, TimeDelta, TimeZone, Timelike};
use filemar_fs::day::Day;
use filemar_fs::time::Timestamp;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::num::NonZeroU16;
use std::str::FromStr;
use std::time::Duration;

const MINUTES_PER_HOUR: u16 = 60;
const MINUTES_PER_DAY: u16 = 24 * MINUTES_PER_HOUR;

/// A time a clock shows, in whole minutes since midnight: 0:00 to 23:59.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClockTime(u16);

impl ClockTime {
    /// The midnight a day ends with, in minutes since the one it begins with.
    pub const DAY_END: u16 = MINUTES_PER_DAY;

    /// The time `hour`:`minute`; `None` where no clock shows it.
    pub fn new(hour: u16, minute: u16) -> Option<ClockTime> {
        (hour < MINUTES_PER_DAY / MINUTES_PER_HOUR && minute < MINUTES_PER_HOUR)
            .then_some(ClockTime(hour * MINUTES_PER_HOUR + minute))
    }

    /// The time now, to the last full five minutes, as the office shows it.
    pub fn shown_now() -> ClockTime {
        const STEP: u16 = 5;
        let now = ClockTime::at(Local::now());
        ClockTime(now.0 / STEP * STEP)
    }

    /// The time now.
    pub fn now() -> ClockTime {
        ClockTime::at(Local::now())
    }

    /// How long a clock goes on showing the time it shows now.
    pub fn minute_lasts() -> Duration {
        const SECONDS: u32 = 60;
        Duration::from_secs(SECONDS.saturating_sub(Local::now().second()).max(1).into())
    }

    /// What a clock shows at `moment`.
    pub(super) fn at(moment: DateTime<Local>) -> ClockTime {
        ClockTime((moment.hour() * u32::from(MINUTES_PER_HOUR) + moment.minute()) as u16)
    }

    /// The full hour `hour`; for constants only, as it does not compile for an hour that is none.
    pub(super) const fn full_hour(hour: u16) -> ClockTime {
        assert!(hour < MINUTES_PER_DAY / MINUTES_PER_HOUR);
        ClockTime(hour * MINUTES_PER_HOUR)
    }

    /// The time `minutes` after midnight; `None` where that is another day.
    pub fn from_minutes(minutes: u16) -> Option<ClockTime> {
        (minutes < MINUTES_PER_DAY).then_some(ClockTime(minutes))
    }

    /// The time the user typed: `9`, `9:30`, `9.30` or `930`.
    pub fn typed(text: &str) -> Option<ClockTime> {
        let text = text.trim();
        let number = |text: &str| text.parse::<u16>().ok();
        match text.split_once([':', '.', ' ']) {
            Some((hour, minute)) => ClockTime::new(number(hour)?, number(minute)?),
            None if text.len() > 2 && text.is_ascii() => {
                let (hour, minute) = text.split_at(text.len() - 2);
                ClockTime::new(number(hour)?, number(minute)?)
            }
            None => ClockTime::new(number(text)?, 0),
        }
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

    /// The end of a slot, in minutes since midnight, as text: midnight is 24:00 there.
    pub fn end_text(minutes: u16) -> String {
        format!("{:02}:{:02}", minutes / MINUTES_PER_HOUR, minutes % MINUTES_PER_HOUR)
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

impl fmt::Display for ClockTime {
    /// The time as files hold it, `09:30`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.hour(), self.minute())
    }
}

/// The text is no time of a clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoClockTime;

impl fmt::Display for NoClockTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not a time of a day")
    }
}

impl std::error::Error for NoClockTime {}

impl FromStr for ClockTime {
    type Err = NoClockTime;

    /// Reads what `Display` writes.
    fn from_str(text: &str) -> Result<ClockTime, NoClockTime> {
        let (hour, minute) = text.split_once(':').ok_or(NoClockTime)?;
        let number = |text: &str| text.parse::<u16>().map_err(|_| NoClockTime);
        ClockTime::new(number(hour)?, number(minute)?).ok_or(NoClockTime)
    }
}

impl Serialize for ClockTime {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for ClockTime {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<ClockTime, D::Error> {
        String::deserialize(d)?.parse().map_err(serde::de::Error::custom)
    }
}

/// A stretch of one day, from a time on for some minutes, at most to midnight.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "StoredSlot")]
pub struct TimeSlot {
    start: ClockTime,
    minutes: NonZeroU16,
}

/// A slot as a file holds it, whether it fits into a day or not.
#[derive(Deserialize)]
struct StoredSlot {
    start: ClockTime,
    minutes: u16,
}

impl TryFrom<StoredSlot> for TimeSlot {
    type Error = SlotError;

    fn try_from(stored: StoredSlot) -> Result<TimeSlot, SlotError> {
        TimeSlot::new(stored.start, stored.minutes)
    }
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

    /// Minutes from midnight to its end: 1440 where that is midnight again.
    pub fn end_minutes(self) -> u16 {
        self.start.0 + self.minutes.get()
    }

    /// Its length in minutes.
    pub fn minutes(self) -> u16 {
        self.minutes.get()
    }

    /// The slot from another time on to the same end; `None` where it would have no length.
    pub fn beginning_at(self, start: ClockTime) -> Option<TimeSlot> {
        TimeSlot::new(start, self.end_minutes().checked_sub(start.0)?).ok()
    }

    /// The slot from the same time on to another end, in minutes since midnight; `None` where that is none.
    pub fn ending_at(self, end: u16) -> Option<TimeSlot> {
        TimeSlot::new(self.start, end.checked_sub(self.start.0)?).ok()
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
