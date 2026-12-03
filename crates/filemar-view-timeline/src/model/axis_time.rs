//! Points and stretches of the timeline's time axis: [`AxisTime`] and [`TimeSpan`]. The axis needs every calendar
//! boundary, so its points are whole seconds with the epoch included; file times (`Timestamp`) cannot hold the epoch.

use chrono::{DateTime, Local, TimeZone};
use filemar_fs::time::Timestamp;

/// A point on the time axis in whole seconds since 1970-01-01 00:00:00 UTC, the epoch included (in UTC the start of
/// 1970, of its first day and of its first hour is the epoch itself). Not a file time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct AxisTime(i64);

impl AxisTime {
    /// Where an item whose time is `time` stands on the axis. An unknown time is a stand-in: such an item stands at
    /// the epoch, in the tower of 1970.
    pub(crate) fn of_item(time: Option<Timestamp>) -> AxisTime {
        time.map_or(AxisTime(0), AxisTime::from)
    }

    pub(super) fn from_secs(secs: i64) -> AxisTime {
        AxisTime(secs)
    }

    /// Seconds since the epoch, for the calendar math.
    pub(super) fn secs(self) -> i64 {
        self.0
    }

    /// The point `secs` seconds later (earlier for a negative count), held at the ends of the axis.
    pub(crate) fn add_secs(self, secs: i64) -> AxisTime {
        AxisTime(self.0.saturating_add(secs))
    }

    /// The local time of the point; `None` where chrono cannot represent it.
    pub(super) fn local(self) -> Option<DateTime<Local>> {
        Local.timestamp_opt(self.0, 0).single().or_else(|| Local.timestamp_opt(self.0, 0).earliest())
    }

    /// The point as a time the date format writes; `None` at the epoch.
    pub(super) fn timestamp(self) -> Option<Timestamp> {
        Timestamp::from_unix(self.0)
    }
}

impl From<Timestamp> for AxisTime {
    fn from(t: Timestamp) -> AxisTime {
        AxisTime(t.unix())
    }
}

/// The stretch of the axis from `start` up to `end` (not included): one unit of time or a group of units.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TimeSpan {
    pub start: AxisTime,
    pub end: AxisTime,
}
