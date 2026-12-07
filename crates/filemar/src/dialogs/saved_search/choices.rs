//! The values the saved search dialog's check boxes, radio buttons and drop-downs hold.

use crate::widgets::bounded::Bounded;
use chrono::NaiveDate;
use filemar_fs::listing::Kind;
use filemar_fs::search::{Modified, Period, SizeUnit};
use filemar_i18n::{Choice, tr_mark};

/// Which kind of date range the dialog shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DateMode {
    Any,
    Within,
    OlderThan,
    Between,
}

impl Choice for DateMode {
    const ALL: &'static [Self] = &[DateMode::Any, DateMode::Within, DateMode::OlderThan, DateMode::Between];

    fn label(self) -> &'static str {
        match self {
            DateMode::Any => tr_mark!("saved_search.any_time"),
            DateMode::Within => tr_mark!("saved_search.within"),
            DateMode::OlderThan => tr_mark!("saved_search.older_than"),
            DateMode::Between => tr_mark!("saved_search.between"),
        }
    }
}

/// The count of a relative date range ("within 3 weeks"), 1–9999.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PeriodCount(u32);

impl PeriodCount {
    pub(super) fn new(count: u32) -> Self {
        Self::snapped(i64::from(count))
    }

    pub(super) fn get(self) -> u32 {
        self.0
    }
}

impl Bounded for PeriodCount {
    const MIN: i64 = 1;
    const MAX: i64 = 9999;

    fn from_number(n: i64) -> Self {
        PeriodCount(n as u32)
    }

    fn number(self) -> i64 {
        i64::from(self.0)
    }
}

/// The chosen values (the typed ones are in the fields).
pub(super) struct Choices {
    pub(super) min_unit: SizeUnit,
    pub(super) max_unit: SizeUnit,
    pub(super) subfolders: bool,
    pub(super) hidden: bool,
    pub(super) kind: Kind,
    pub(super) date_mode: DateMode,
    pub(super) period: Period,
}

/// A date range as the dialog shows it: its kind, the count and unit of a relative range (a week when it has none)
/// and the two dates of a fixed one.
pub(super) fn date_range(modified: &Modified) -> (DateMode, u32, Period, Option<NaiveDate>, Option<NaiveDate>) {
    match modified {
        Modified::Any => (DateMode::Any, 7, Period::Days, None, None),
        Modified::Within { count, unit } => (DateMode::Within, *count, *unit, None, None),
        Modified::OlderThan { count, unit } => (DateMode::OlderThan, *count, *unit, None, None),
        Modified::Between { from, to } => (DateMode::Between, 7, Period::Days, *from, *to),
    }
}
