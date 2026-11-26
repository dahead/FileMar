//! Saved searches: a folder plus criteria (name, file types, content, kind, size, date modified) that the user keeps
//! and opens as a virtual tab (`::Search:<name>`). Each opening searches live below the folder again (no index);
//! the criteria are checked while walking, so the result limit counts matches only. The quick filters of the list
//! are separate from the criteria: they only narrow what a finished search shows.

mod criteria;

pub use criteria::{Criteria, Hit, parse_date, run};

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
pub fn parse_extensions(text: &str) -> Vec<String> {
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

/// The search called `name`.
pub fn by_name<'a>(list: &'a [SavedSearch], name: &str) -> Option<&'a SavedSearch> {
    list.iter().find(|s| s.name == name)
}

/// The search with the id `id`.
pub fn by_id<'a>(list: &'a [SavedSearch], id: &str) -> Option<&'a SavedSearch> {
    list.iter().find(|s| s.id == id)
}

/// Whether another search than the one with id `except` is called `name` (names compare case-insensitively).
pub fn name_taken(list: &[SavedSearch], name: &str, except: &str) -> bool {
    let name = name.trim().to_lowercase();
    list.iter().any(|s| s.id != except && s.name.to_lowercase() == name)
}

/// The name a search of `folder` gets when the user gives none: the folder's name, or with `-1`, `-2` … behind it
/// when another search has it already.
pub fn suggest_name(list: &[SavedSearch], folder: &str, except: &str, fallback: &str) -> String {
    let trimmed = folder.trim().trim_end_matches(['/', '\\']);
    // A root (`/`) has no name of its own.
    let base = match trimmed.rsplit(['/', '\\']).next() {
        Some(last) if !last.is_empty() => last,
        _ => fallback,
    };
    if !name_taken(list, base, except) {
        return base.to_owned();
    }
    (1..).map(|n| format!("{base}-{n}")).find(|n| !name_taken(list, n, except)).unwrap_or_default()
}

/// Puts `search` into `list`: replaces the entry with its id, else appends it. Returns the index.
pub fn upsert(list: &mut Vec<SavedSearch>, search: SavedSearch) -> usize {
    match list.iter().position(|s| s.id == search.id) {
        Some(i) => {
            list[i] = search;
            i
        }
        None => {
            list.push(search);
            list.len() - 1
        }
    }
}

/// Moves the entry at `from` by `delta` places (clamped); returns whether it moved.
pub fn move_by(list: &mut [SavedSearch], from: usize, delta: isize) -> bool {
    let to = from as isize + delta;
    if from >= list.len() || to < 0 || to as usize >= list.len() || delta == 0 {
        return false;
    }
    let to = to as usize;
    if from < to {
        list[from..=to].rotate_left(1);
    } else {
        list[to..=from].rotate_right(1);
    }
    true
}
