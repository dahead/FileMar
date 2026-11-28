//! The values the saved search dialog's check boxes, radio buttons and drop-downs hold.

use filemar_fs::listing::Kind;
use filemar_fs::search::{Modified, Period, SizeUnit};

/// Which kind of date range the dialog shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DateMode {
    Any,
    Within,
    OlderThan,
    Between,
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
pub(super) fn date_range(modified: &Modified) -> (DateMode, u32, Period, &str, &str) {
    match modified {
        Modified::Any => (DateMode::Any, 7, Period::Days, "", ""),
        Modified::Within { count, unit } => (DateMode::Within, *count, *unit, "", ""),
        Modified::OlderThan { count, unit } => (DateMode::OlderThan, *count, *unit, "", ""),
        Modified::Between { from, to } => (DateMode::Between, 7, Period::Days, from.as_str(), to.as_str()),
    }
}
