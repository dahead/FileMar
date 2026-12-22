//! How light it is outside at a time of a day ([`Daylight`]): how high the sun stands, from the day of the year and
//! the time, and from that how much of the day, the dusk and the direct sun there is.

use super::clock::ClockTime;
use chrono::Local;
use filemar_fs::day::Day;
use std::time::Duration;

/// Where the office stands: the middle of Germany, as filemar does not ask where the user is.
const LATITUDE: f32 = 51.0;
/// The hour at which the sun stands highest there, by the clock in winter.
const NOON: f32 = 12.3;
/// How far the sun stands from the equator at midsummer and midwinter.
const TILT: f32 = 23.4;
/// The days from midwinter to the end of the year.
const DAYS_AFTER_MIDWINTER: f32 = 10.0;
const DAYS_PER_YEAR: f32 = 365.0;
const DEGREES_PER_HOUR: f32 = 15.0;
const MINUTES_PER_HOUR: f32 = 60.0;
/// The minutes between two looks at the sky: in between it changes too little to see.
const STEP: u16 = 5;
/// The minutes of the day at which the sun begins and ends its way past the window.
const WAY: (f32, f32) = (460.0, 1000.0);

/// The light outside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Daylight {
    /// The sun's angle over the horizon in degrees, negative below it.
    height: f32,
    /// How far the sun is on its way past the window, 0 in the morning to 1 in the evening.
    way: f32,
}

impl Daylight {
    /// The light outside now.
    pub fn now() -> Daylight {
        let now = Local::now();
        Daylight::at(Day::of_date(now.date_naive()), ClockTime::at(now))
    }

    /// The light on `day` at `time`; it changes in steps of a few minutes.
    fn at(day: Day, time: ClockTime) -> Daylight {
        let minutes = f32::from(time.minutes() / STEP * STEP);
        let day_of_year = day.days_since(day.year().month_start(0).unwrap_or(day)) as f32;
        let declination =
            -TILT.to_radians() * ((day_of_year + DAYS_AFTER_MIDWINTER) / DAYS_PER_YEAR * std::f32::consts::TAU).cos();
        let hour_angle = ((minutes / MINUTES_PER_HOUR - NOON) * DEGREES_PER_HOUR).to_radians();
        let latitude = LATITUDE.to_radians();
        let sine = latitude.sin() * declination.sin() + latitude.cos() * declination.cos() * hour_angle.cos();
        Daylight { height: sine.asin().to_degrees(), way: ((minutes - WAY.0) / (WAY.1 - WAY.0)).clamp(0.0, 1.0) }
    }

    /// How long the light outside stays as it is now, at most a minute more.
    pub fn lasts() -> Duration {
        let time = ClockTime::at(Local::now());
        Duration::from_secs(60 * u64::from(STEP - time.minutes() % STEP))
    }

    /// The sun's angle over the horizon in degrees, negative below it.
    pub fn height(self) -> f32 {
        self.height
    }

    /// How far the sun is on its way past the window, 0 in the morning to 1 in the evening.
    pub fn way(self) -> f32 {
        self.way
    }

    /// How much of the day's light there is, 0 at night to 1.
    pub fn day(self) -> f32 {
        smooth(-7.0, 10.0, self.height)
    }

    /// How much of the sun itself comes in, 0 before it rose to 1.
    pub fn sun(self) -> f32 {
        smooth(-1.0, 7.0, self.height)
    }

    /// How warm the sky glows around sunrise and sunset, 0 to 1.
    pub fn dusk(self) -> f32 {
        smooth(-11.0, -1.0, self.height) * (1.0 - smooth(3.0, 17.0, self.height))
    }

    /// Whether one would switch the light on.
    pub fn is_dark(self) -> bool {
        const DIM: f32 = 4.0;
        self.height < DIM
    }
}

/// 0 up to `from`, 1 from `to` on, and a soft way between.
fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let x = ((x - from) / (to - from)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}
