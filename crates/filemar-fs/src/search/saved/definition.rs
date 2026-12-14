//! A saved search's definition: where, what (name, kinds, extensions, size, date) and how it is shown.

use crate::listing::{Age, ExtList, Kind, MinSize, NamePatterns};
use crate::path::LocalPath;
use crate::search::ContentQuery;
use chrono::NaiveDate;
use filemar_i18n::{Choice, tr_mark};
use serde::{Deserialize, Serialize};

/// A size limit as entered: a number and its unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SizeLimit {
    pub value: u64,
    pub unit: SizeUnit,
}

impl SizeLimit {
    pub fn bytes(self) -> u64 {
        self.value.saturating_mul(self.unit.bytes())
    }
}

impl From<MinSize> for Option<SizeLimit> {
    /// The quick filter's size as a criterion (`None`: any size).
    fn from(size: MinSize) -> Self {
        let limit = |value, unit| Some(SizeLimit { value, unit });
        match size {
            MinSize::Any => None,
            MinSize::OneMb => limit(1, SizeUnit::Mb),
            MinSize::HundredMb => limit(100, SizeUnit::Mb),
            MinSize::OneGb => limit(1, SizeUnit::Gb),
        }
    }
}

impl std::fmt::Display for SizeLimit {
    /// `100 MB`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.value, self.unit.symbol())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SizeUnit {
    Kb,
    #[default]
    Mb,
    Gb,
}

impl SizeUnit {
    pub const ALL: [SizeUnit; 3] = [SizeUnit::Kb, SizeUnit::Mb, SizeUnit::Gb];

    pub fn bytes(self) -> u64 {
        match self {
            SizeUnit::Kb => 1 << 10,
            SizeUnit::Mb => 1 << 20,
            SizeUnit::Gb => 1 << 30,
        }
    }

    /// The unit's symbol ("KB"); the same in every language.
    pub fn symbol(self) -> &'static str {
        match self {
            SizeUnit::Kb => "KB",
            SizeUnit::Mb => "MB",
            SizeUnit::Gb => "GB",
        }
    }
}

/// The unit of a relative date range.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Period {
    #[default]
    Days,
    Weeks,
    Months,
    Years,
}

impl Choice for Period {
    const ALL: &'static [Self] = &[Period::Days, Period::Weeks, Period::Months, Period::Years];

    fn label(self) -> &'static str {
        match self {
            Period::Days => tr_mark!("saved_search.days"),
            Period::Weeks => tr_mark!("saved_search.weeks"),
            Period::Months => tr_mark!("saved_search.months"),
            Period::Years => tr_mark!("saved_search.years"),
        }
    }
}

/// Which modification dates match. Relative ranges count back from the moment the search runs.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Modified {
    #[default]
    Any,
    /// Modified in the last `count` periods.
    Within { count: u32, unit: Period },
    /// Modified more than `count` periods ago.
    OlderThan { count: u32, unit: Period },
    /// Modified on one of the days from `from` to `to` (local dates, both included; an end left out is open).
    Between {
        #[serde(with = "date_text")]
        from: Option<NaiveDate>,
        #[serde(with = "date_text")]
        to: Option<NaiveDate>,
    },
}

impl From<Age> for Modified {
    /// The quick filter's date as a criterion, counted back from when the search runs (this week: seven days).
    fn from(age: Age) -> Self {
        let within = |count, unit| Modified::Within { count, unit };
        match age {
            Age::Any => Modified::Any,
            Age::Today => within(1, Period::Days),
            Age::ThisWeek => within(7, Period::Days),
            Age::ThisMonth => within(1, Period::Months),
            Age::ThisYear => within(1, Period::Years),
        }
    }
}

/// A typed date: `YYYY-MM-DD` or `DD.MM.YYYY`.
pub fn parse_date(text: &str) -> Option<NaiveDate> {
    let text = text.trim();
    NaiveDate::parse_from_str(text, "%Y-%m-%d").or_else(|_| NaiveDate::parse_from_str(text, "%d.%m.%Y")).ok()
}

/// The written spelling of a date: `YYYY-MM-DD`.
pub fn date_text(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

/// An `Option<NaiveDate>` stored as [`date_text`], `""` for `None`; read with [`parse_date`], so a date written
/// as `DD.MM.YYYY` still reads.
mod date_text {
    use super::{NaiveDate, parse_date};
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(date: &Option<NaiveDate>, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&date.map(super::date_text).unwrap_or_default())
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<NaiveDate>, D::Error> {
        Ok(parse_date(&String::deserialize(d)?))
    }
}

/// An `Option<NamePatterns>` stored as the text typed, `""` for `None`.
mod patterns_text {
    use crate::listing::NamePatterns;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(patterns: &Option<NamePatterns>, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(patterns.as_ref().map_or("", NamePatterns::text))
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<NamePatterns>, D::Error> {
        Ok(NamePatterns::new(&String::deserialize(d)?))
    }
}

/// Where a saved search searches. Stored as the folder's text, `""` for [`SearchRoot::Shown`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SearchRoot {
    /// Below the folder shown where the search is opened (a search that follows the user around).
    #[default]
    Shown,
    /// Below a folder of its own.
    Folder(LocalPath),
}

impl SearchRoot {
    /// The folder to search below, where `shown` is the folder shown where the search was opened (`None`: none
    /// was, so a search without a folder of its own cannot run).
    pub fn resolve<'a>(&'a self, shown: Option<&'a LocalPath>) -> Option<&'a LocalPath> {
        match self {
            SearchRoot::Shown => shown,
            SearchRoot::Folder(folder) => Some(folder),
        }
    }

    /// The folder of its own, if it has one.
    pub fn folder(&self) -> Option<&LocalPath> {
        match self {
            SearchRoot::Shown => None,
            SearchRoot::Folder(folder) => Some(folder),
        }
    }
}

impl Serialize for SearchRoot {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            SearchRoot::Folder(folder) => folder.serialize(s),
            SearchRoot::Shown => s.serialize_str(""),
        }
    }
}

impl<'de> Deserialize<'de> for SearchRoot {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        Ok(if text.is_empty() { SearchRoot::Shown } else { SearchRoot::Folder(LocalPath::stored(text)) })
    }
}

crate::uid_type!(
    /// A saved search's id: stays the same when the search is renamed or edited (open tabs follow it).
    pub SavedSearchId
);

/// One saved search. Every criterion left empty matches everything.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedSearch {
    /// A search read without one gets a new id.
    pub id: SavedSearchId,
    pub name: String,
    /// Where it searches: below a folder of its own, or below the folder shown where it is opened.
    pub folder: SearchRoot,
    pub subfolders: bool,
    pub hidden: bool,
    /// The names that match: parts of the name or wildcard patterns, any of them (`bericht*; rechnung`);
    /// case-insensitive. `None`: every name. Stored as the text typed (`name_pattern`).
    #[serde(rename = "name_pattern", with = "patterns_text")]
    pub name_patterns: Option<NamePatterns>,
    /// The file types that match; empty: every type.
    pub extensions: ExtList,
    /// Texts the files contain, any of them (full-text search; `None`: names only). Stored as the text typed
    /// (`"invoice";"bill"` for several).
    #[serde(with = "crate::search::query::optional_text")]
    pub content: Option<ContentQuery>,
    pub kind: Kind,
    pub min_size: Option<SizeLimit>,
    pub max_size: Option<SizeLimit>,
    pub modified: Modified,
}

impl Default for SavedSearch {
    /// A new search (with a new id) that matches everything below no folder yet.
    fn default() -> Self {
        Self {
            id: SavedSearchId::new(),
            name: String::new(),
            folder: SearchRoot::Shown,
            subfolders: true,
            hidden: false,
            name_patterns: None,
            extensions: ExtList::default(),
            content: None,
            kind: Kind::Any,
            min_size: None,
            max_size: None,
            modified: Modified::Any,
        }
    }
}

impl SavedSearch {
    /// Whether the search has the same criteria as `other` (name and id aside).
    pub fn same_criteria(&self, other: &SavedSearch) -> bool {
        let strip = |s: &SavedSearch| SavedSearch { id: self.id, name: String::new(), ..s.clone() };
        strip(self) == strip(other)
    }
}
