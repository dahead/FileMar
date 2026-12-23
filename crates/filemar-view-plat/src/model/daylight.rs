//! The light of the sky outdoors, by the computer's clock: morning, day, evening and night, each fading in from the
//! one before for its first half hour.

use chrono::{NaiveTime, Timelike as _};
use std::time::Duration;

/// How long a time of day takes to fade in from the one before (seconds).
const FADE: u32 = 30 * 60;
/// How often the sky changes a little while one fades in.
const FADE_STEP: Duration = Duration::from_secs(60);
const HOUR: u32 = 3600;
const DAY: u32 = 24 * HOUR;

/// A time of day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DayTime {
    Morning,
    Day,
    Evening,
    Night,
}

impl DayTime {
    /// When it begins (seconds after midnight).
    fn begins(self) -> u32 {
        match self {
            DayTime::Morning => 5 * HOUR,
            DayTime::Day => 9 * HOUR,
            DayTime::Evening => 18 * HOUR,
            DayTime::Night => 21 * HOUR,
        }
    }

    fn before(self) -> DayTime {
        match self {
            DayTime::Morning => DayTime::Night,
            DayTime::Day => DayTime::Morning,
            DayTime::Evening => DayTime::Day,
            DayTime::Night => DayTime::Evening,
        }
    }

    fn after(self) -> DayTime {
        match self {
            DayTime::Morning => DayTime::Day,
            DayTime::Day => DayTime::Evening,
            DayTime::Evening => DayTime::Night,
            DayTime::Night => DayTime::Morning,
        }
    }

    /// The time of day `second` seconds after midnight.
    fn at(second: u32) -> DayTime {
        // Before the morning it is still the night of the day before.
        let begun = [DayTime::Night, DayTime::Evening, DayTime::Day, DayTime::Morning];
        begun.into_iter().find(|t| second >= t.begins()).unwrap_or(DayTime::Night)
    }
}

/// The light at a moment: the time of day, and how far it has faded in from the one before.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Daylight {
    time: DayTime,
    /// 0 to 1.
    faded_in: f32,
    /// How long the sky stays as it is.
    lasts: Duration,
}

impl Daylight {
    /// The light when the clock says `clock`.
    pub(crate) fn at(clock: NaiveTime) -> Daylight {
        let second = clock.num_seconds_from_midnight();
        let time = DayTime::at(second);
        let since = (second + DAY - time.begins()) % DAY;
        let left = (time.after().begins() + DAY - second) % DAY;
        let lasts = if since < FADE { FADE_STEP } else { Duration::from_secs(u64::from(left)) };
        Daylight { time, faded_in: (since as f32 / FADE as f32).min(1.0), lasts }
    }

    /// How long the sky stays as it is.
    pub(crate) fn lasts(self) -> Duration {
        self.lasts
    }

    /// What `of` says of the time of day, while it fades in `mix`ed with what it says of the one before (`mix` gets
    /// how far it has come, 0 to 1).
    pub(crate) fn blend<T>(self, of: impl Fn(DayTime) -> T, mix: impl Fn(T, T, f32) -> T) -> T {
        if self.faded_in >= 1.0 { of(self.time) } else { mix(of(self.time.before()), of(self.time), self.faded_in) }
    }
}
