//! A saved search's definition: where, what (name, kinds, extensions, size, date) and how it is shown.

use crate::listing::filter::Kind;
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

impl Period {
    pub const ALL: [Period; 4] = [Period::Days, Period::Weeks, Period::Months, Period::Years];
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
    /// Modified on one of the days from `from` to `to` (local dates `YYYY-MM-DD`, both included; an empty end is
    /// open).
    Between { from: String, to: String },
}

/// One saved search. Every criterion left empty matches everything.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedSearch {
    /// Stays the same when the search is renamed or edited (open tabs follow it).
    pub id: String,
    pub name: String,
    /// The folder searched below.
    pub folder: String,
    pub subfolders: bool,
    pub hidden: bool,
    /// Part of the name, or a wildcard pattern matched against the whole name (`bericht*`); case-insensitive.
    pub name_pattern: String,
    /// File types as typed (`jpg; png, pdf`); see [`parse_extensions`].
    pub extensions: String,
    /// Text the files contain (full-text search; empty: names only).
    pub content: String,
    pub kind: Kind,
    pub min_size: Option<SizeLimit>,
    pub max_size: Option<SizeLimit>,
    pub modified: Modified,
}

impl Default for SavedSearch {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            folder: String::new(),
            subfolders: true,
            hidden: false,
            name_pattern: String::new(),
            extensions: String::new(),
            content: String::new(),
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
        let strip = |s: &SavedSearch| SavedSearch { id: String::new(), name: String::new(), ..s.clone() };
        strip(self) == strip(other)
    }
}

/// The extensions of a typed list (`*.jpg; .png, pdf` → `jpg`, `png`, `pdf`): lowercase, without dots or
/// wildcards, each once.
pub(crate) fn parse_extensions(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in text.split([';', ',', ' ', '\t']) {
        let ext = part.trim().trim_start_matches('*').trim_start_matches('.');
        if ext.is_empty() {
            continue;
        }
        let ext: String = ext.chars().flat_map(char::to_lowercase).collect();
        if !out.contains(&ext) {
            out.push(ext);
        }
    }
    out
}
