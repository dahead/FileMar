//! The values the saved search dialog's check boxes, radio buttons and drop-downs hold.

use crate::widgets::bounded::Bounded;
use chrono::NaiveDate;
use filemar_fs::listing::Kind;
use filemar_fs::search::{Modified, Period, SizeUnit};
use filemar_i18n::{Choice, t, tr_mark};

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

/// A date range as the dialog's fields start with it.
pub(super) struct DateInput {
    pub(super) mode: DateMode,
    /// Count and unit of a relative range (a week when the range is not relative).
    pub(super) count: u32,
    pub(super) period: Period,
    /// The two dates of a fixed range.
    pub(super) from: Option<NaiveDate>,
    pub(super) to: Option<NaiveDate>,
}

impl DateInput {
    pub(super) fn of(modified: &Modified) -> DateInput {
        let week = |mode| DateInput { mode, count: 7, period: Period::Days, from: None, to: None };
        match *modified {
            Modified::Any => week(DateMode::Any),
            Modified::Within { count, unit } => DateInput { count, period: unit, ..week(DateMode::Within) },
            Modified::OlderThan { count, unit } => DateInput { count, period: unit, ..week(DateMode::OlderThan) },
            Modified::Between { from, to } => DateInput { from, to, ..week(DateMode::Between) },
        }
    }
}

/// Why the search cannot be saved yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SavedSearchProblem {
    FolderNeeded,
    /// A saved search runs only on this computer.
    FolderOnServer,
    FolderNotFound,
    /// Another saved search has the name.
    NameTaken,
    /// A size is no whole number.
    SizeInvalid,
    /// The smallest size is above the largest.
    SizeRange,
    /// A date cannot be read, or the range has neither date.
    DateInvalid,
}

impl std::fmt::Display for SavedSearchProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            SavedSearchProblem::FolderNeeded => t("saved_search.folder_needed"),
            SavedSearchProblem::FolderOnServer => t("list.search_not_on_server"),
            SavedSearchProblem::FolderNotFound => t("saved_search.folder_not_found"),
            SavedSearchProblem::NameTaken => t("saved_search.name_taken"),
            SavedSearchProblem::SizeInvalid => t("saved_search.size_invalid"),
            SavedSearchProblem::SizeRange => t("saved_search.size_range"),
            SavedSearchProblem::DateInvalid => t("saved_search.date_invalid"),
        })
    }
}
