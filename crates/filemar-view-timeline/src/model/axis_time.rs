//! Points and stretches of the timeline's time axis: [`AxisTime`] and [`TimeSpan`]; where an item stands on it
//! ([`When`]: at a time, or among the items without a date); and what a tower or a label stands for ([`Stretch`]:
//! one unit of time, a [`UnitSpan`], or the items without a date). The axis needs every calendar boundary, so its
//! points are whole seconds with the epoch included; file times (`Timestamp`) cannot hold the epoch.

use super::unit::TimeUnit;
use chrono::{DateTime, Local, TimeZone};
use filemar_fs::time::Timestamp;

/// A point on the time axis in whole seconds since 1970-01-01 00:00:00 UTC, the epoch included (in UTC the start of
/// 1970, of its first day and of its first hour is the epoch itself). Not a file time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct AxisTime(i64);

impl AxisTime {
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

/// Where an item or a tower stands on the axis: at a time, or with the items without a known date, which come
/// before every time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum When {
    NoDate,
    At(AxisTime),
}

impl When {
    /// Where an item whose time is `time` stands.
    pub(crate) fn of(time: Option<Timestamp>) -> When {
        time.map_or(When::NoDate, |t| When::At(AxisTime::from(t)))
    }

    pub(crate) fn time(self) -> Option<AxisTime> {
        match self {
            When::NoDate => None,
            When::At(time) => Some(time),
        }
    }
}

/// One unit of time on the axis: the `unit` starting at `start`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct UnitSpan {
    pub start: AxisTime,
    pub unit: TimeUnit,
}

impl UnitSpan {
    /// The stretch of the axis it covers, up to the start of the next unit.
    pub(crate) fn span(self) -> TimeSpan {
        super::calendar::span(self.start, self.unit)
    }
}

/// What a tower or an axis label stands for: one unit of time, or the items without a date.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Stretch {
    NoDate,
    Unit(UnitSpan),
}

/// The row of the axis a label stands in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LabelRow {
    /// The unit's own row: the label names the unit within the coarser one ("March", "14").
    Minor,
    /// The context row above a finer unit: the label names the whole unit ("March 2026").
    Major,
}
