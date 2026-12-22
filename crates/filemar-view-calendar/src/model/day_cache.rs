//! `DayCache`: the local day of each file's time, looked up once per quarter hour.

use filemar_fs::day::Day;
use filemar_fs::time::Timestamp;
use std::collections::HashMap;

/// A quarter hour of the clock, counted from the epoch, and the local day it lies on.
#[derive(Clone, Copy)]
struct QuarterDay {
    quarter: i64,
    day: Day,
}

/// The day of a local time, cached by quarter hour: local days start at a quarter hour in every time zone
/// of our time (offsets and clock changes are whole quarter hours), so every time of one quarter hour lies on the
/// same day, and files changed close together need no time zone lookup.
#[derive(Default)]
pub(super) struct DayCache {
    quarters: HashMap<i64, Day>,
    last: Option<QuarterDay>,
}

impl DayCache {
    const QUARTER: i64 = 15 * 60;
    /// Quarter hours kept at most (about 6 MB); the cache starts over beyond.
    const MAX: usize = 1 << 18;

    pub(super) fn day(&mut self, t: Timestamp) -> Option<Day> {
        let quarter = t.unix().div_euclid(Self::QUARTER);
        if let Some(last) = self.last
            && last.quarter == quarter
        {
            return Some(last.day);
        }
        let day = match self.quarters.get(&quarter) {
            Some(&day) => day,
            None => {
                let day = Day::of_time(t)?;
                if self.quarters.len() >= Self::MAX {
                    self.quarters.clear();
                }
                self.quarters.insert(quarter, day);
                day
            }
        };
        self.last = Some(QuarterDay { quarter, day });
        Some(day)
    }
}
