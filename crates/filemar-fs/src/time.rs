//! Points in time of files and folders: [`Timestamp`], whole seconds since the Unix epoch. A time a file system,
//! an archive or a server does not record is `Option::None`, never a number with that meaning.

use chrono::{DateTime, Local, TimeZone};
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
