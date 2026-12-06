//! Points in time of files and folders: [`Timestamp`], whole seconds since the Unix epoch. A time a file system,
//! an archive or a server does not record is `Option::None`, never a number with that meaning.

use chrono::{DateTime, Local, TimeZone};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::num::NonZeroI64;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A point in time in whole seconds since 1970-01-01 00:00:00 UTC (earlier times are negative). The epoch itself
/// cannot be represented: file systems and formats write it for "not recorded", so it reads as unknown, and
/// `Option<Timestamp>` takes no more room than the seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(NonZeroI64);

impl Timestamp {
    /// The time `secs` seconds after the epoch; `None` for the epoch itself (unknown).
    pub fn from_unix(secs: i64) -> Option<Timestamp> {
        NonZeroI64::new(secs).map(Timestamp)
    }

    /// The time of `t`, cut to whole seconds (towards the past, also before the epoch).
    pub fn from_system(t: SystemTime) -> Option<Timestamp> {
        let secs = match t.duration_since(UNIX_EPOCH) {
            Ok(d) => i64::try_from(d.as_secs()).ok()?,
            Err(e) => {
                let before = e.duration();
                let whole = i64::try_from(before.as_secs()).ok()?;
                if before.subsec_nanos() > 0 { whole.checked_add(1)?.checked_neg()? } else { -whole }
            }
        };
        Self::from_unix(secs)
    }

    /// The current time. A clock standing exactly at the epoch reads as one second after it.
    pub fn now() -> Timestamp {
        const ONE: NonZeroI64 = NonZeroI64::new(1).unwrap();
        Self::from_system(SystemTime::now()).unwrap_or(Timestamp(ONE))
    }

    /// The time as the system clock counts it.
    pub fn to_system(self) -> SystemTime {
        let secs = self.0.get();
        match u64::try_from(secs) {
            Ok(after) => UNIX_EPOCH + Duration::from_secs(after),
            Err(_) => UNIX_EPOCH - Duration::from_secs(secs.unsigned_abs()),
        }
    }

    /// Seconds since the epoch, for stored formats, protocols and the OS.
    pub fn unix(self) -> i64 {
        self.0.get()
    }

    /// The instant in the local time zone; `None` when chrono cannot represent it.
    pub fn local(self) -> Option<DateTime<Local>> {
        Local.timestamp_opt(self.0.get(), 0).single()
    }

    /// The time `self` lies after `earlier`; `None` when it lies before it.
    pub fn since(self, earlier: Timestamp) -> Option<Duration> {
        let secs = self.0.get().checked_sub(earlier.0.get())?;
        u64::try_from(secs).ok().map(Duration::from_secs)
    }

    /// How long ago `self` lies as of `now`; zero for a time after `now`.
    pub fn age(self, now: Timestamp) -> Duration {
        now.since(self).unwrap_or_default()
    }

    /// The time `d` before `self`; `None` when it cannot be represented.
    pub fn checked_sub(self, d: Duration) -> Option<Timestamp> {
        let secs = i64::try_from(d.as_secs()).ok()?;
        Self::from_unix(self.0.get().checked_sub(secs)?)
    }

    /// A key that orders unknown times before every known one and known times by time, as an unsigned number
    /// (radix and prefix sorts).
    pub fn order_key(time: Option<Timestamp>) -> u64 {
        // Shifts i64 order into u64 order; `i64::MIN` (year −292 billion) shares 0 with unknown.
        time.map_or(0, |t| (t.0.get() as u64) ^ (1 << 63))
    }
}

/// Stored as its Unix seconds; a stored `0` is no time and does not read as one.
impl Serialize for Timestamp {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_i64(self.unix())
    }
}

impl<'de> Deserialize<'de> for Timestamp {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let secs = i64::deserialize(d)?;
        Timestamp::from_unix(secs).ok_or_else(|| serde::de::Error::custom("0 is no point in time"))
    }
}

/// Serde form of an `Option<Timestamp>` stored as plain seconds with `0` for unknown (`#[serde(with = …)]`), for
/// fields that have always been written that way. Its reader also takes `null` as unknown, so it serves fields
/// written as `null` or seconds as well (`deserialize_with`).
pub mod zero_unknown {
    use super::Timestamp;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(time: &Option<Timestamp>, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_i64(time.map_or(0, Timestamp::unix))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Timestamp>, D::Error> {
        Ok(Option::<i64>::deserialize(d)?.and_then(Timestamp::from_unix))
    }
}
