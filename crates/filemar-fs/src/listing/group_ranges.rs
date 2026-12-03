//! The size and date groups of "Group by" (Explorer's): size groups by its thresholds (Tiny up to 16 KB, Small up
//! to 1 MB, …), date groups by its wording (Today, Yesterday, Earlier this week, …).

use crate::time::Timestamp;
use chrono::{Datelike, NaiveDate};
use filemar_i18n::tr_mark;

/// A size group of files, smallest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SizeGroup {
    Empty,
    Tiny,
    Small,
    Medium,
    Large,
    Huge,
    Gigantic,
}

impl SizeGroup {
    pub const ALL: [SizeGroup; 7] = [
        SizeGroup::Empty,
        SizeGroup::Tiny,
        SizeGroup::Small,
        SizeGroup::Medium,
        SizeGroup::Large,
        SizeGroup::Huge,
        SizeGroup::Gigantic,
    ];

    /// The largest size in the group (included); `None`: no upper bound.
    pub const fn upper_bound(self) -> Option<u64> {
        match self {
            SizeGroup::Empty => Some(0),
            SizeGroup::Tiny => Some(16 << 10),
            SizeGroup::Small => Some(1 << 20),
            SizeGroup::Medium => Some(128 << 20),
            SizeGroup::Large => Some(1 << 30),
            SizeGroup::Huge => Some(4 << 30),
            SizeGroup::Gigantic => None,
        }
    }

    /// The group of a file of `size` bytes.
    pub fn of(size: u64) -> Self {
        let fits = |g: &SizeGroup| g.upper_bound().is_none_or(|bound| size <= bound);
        Self::ALL.into_iter().find(fits).unwrap_or(SizeGroup::Gigantic)
    }

    /// The group's name (a message id).
    pub const fn label(self) -> &'static str {
        match self {
            SizeGroup::Empty => tr_mark!("list.empty"),
            SizeGroup::Tiny => tr_mark!("list.size_tiny"),
            SizeGroup::Small => tr_mark!("list.size_small"),
            SizeGroup::Medium => tr_mark!("list.size_medium"),
            SizeGroup::Large => tr_mark!("list.size_large"),
            SizeGroup::Huge => tr_mark!("list.size_huge"),
            SizeGroup::Gigantic => tr_mark!("list.size_gigantic"),
        }
    }
}

/// A date group, newest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DateGroup {
    Today,
    Yesterday,
    EarlierThisWeek,
    LastWeek,
    EarlierThisMonth,
    LastMonth,
    EarlierThisYear,
    /// Before this year, and items without the time.
    LongAgo,
}

impl DateGroup {
    /// The groups that start at a day, newest first: every one but [`DateGroup::LongAgo`].
    const STARTING: [DateGroup; 7] = [
        DateGroup::Today,
        DateGroup::Yesterday,
        DateGroup::EarlierThisWeek,
        DateGroup::LastWeek,
        DateGroup::EarlierThisMonth,
        DateGroup::LastMonth,
        DateGroup::EarlierThisYear,
    ];

    /// The group's name (a message id).
    pub const fn label(self) -> &'static str {
        match self {
            DateGroup::Today => tr_mark!("common.today"),
            DateGroup::Yesterday => tr_mark!("common.yesterday"),
            DateGroup::EarlierThisWeek => tr_mark!("list.earlier_week"),
            DateGroup::LastWeek => tr_mark!("list.last_week"),
            DateGroup::EarlierThisMonth => tr_mark!("list.earlier_month"),
            DateGroup::LastMonth => tr_mark!("list.last_month"),
            DateGroup::EarlierThisYear => tr_mark!("list.earlier_year"),
            DateGroup::LongAgo => tr_mark!("list.long_time_ago"),
        }
    }
}

/// The date groups as seen from one day: where each starts, worked out once for every item sorted into them.
pub(super) struct DateGroups {
    /// The start (local time) of each group of [`DateGroup::STARTING`]; `None` for a day before the earliest time
    /// chrono knows, which every known time lies after.
    starts: [Option<Timestamp>; 7],
}

impl DateGroups {
    pub(super) fn new(today: NaiveDate) -> Self {
        let midnight = crate::listing::datetime::local_day_start;
        let monday = today - chrono::Days::new(today.weekday().num_days_from_monday().into());
        let month = today.with_day(1).unwrap_or(today);
        let last_month = (month - chrono::Days::new(1)).with_day(1).unwrap_or(month);
        let year = today.with_ordinal(1).unwrap_or(today);
        let starts = [
            midnight(today),
            midnight(today - chrono::Days::new(1)),
            midnight(monday),
            midnight(monday - chrono::Days::new(7)),
            midnight(month),
            midnight(last_month),
            midnight(year),
        ];
        DateGroups { starts }
    }

    /// The group of an item with the time `time`.
    pub(super) fn of(&self, time: Option<Timestamp>) -> DateGroup {
        let Some(time) = time else { return DateGroup::LongAgo };
        let after = |start: &Option<Timestamp>| start.is_none_or(|s| time >= s);
        DateGroup::STARTING
            .into_iter()
            .zip(&self.starts)
            .find(|(_, start)| after(start))
            .map_or(DateGroup::LongAgo, |(g, _)| g)
    }
}
