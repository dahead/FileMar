//! Filtering on index vectors: the text filter plus the quick filters (size, age, kind, extension),
//! all AND-combined. The order of the input index vector is kept.

use super::Listing;
use chrono::{Datelike, Local, NaiveDate, TimeZone};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

/// Above this many items filtering runs in parallel.
const PARALLEL_THRESHOLD: usize = 20_000;

/// The typed filter text: with `*` or `?` it is a wildcard pattern matched against the whole name,
/// otherwise a substring. Always case-insensitive; surrounding spaces are ignored.
pub enum TextFilter {
    Substring(Box<memchr::memmem::Finder<'static>>),
    Wildcard(Vec<u8>),
}

impl TextFilter {
    /// `None` for an empty filter (everything matches).
    pub fn new(text: &str) -> Option<Self> {
        let lower = text.trim().to_lowercase();
        if lower.is_empty() {
            None
        } else if lower.contains(['*', '?']) {
            Some(TextFilter::Wildcard(lower.into_bytes()))
        } else {
            Some(TextFilter::Substring(Box::new(memchr::memmem::Finder::new(lower.as_bytes()).into_owned())))
        }
    }

    /// `name_lower` must be lowercase (see [`Listing::lower`]).
    pub fn matches(&self, name_lower: &str) -> bool {
        match self {
            TextFilter::Substring(f) => f.find(name_lower.as_bytes()).is_some(),
            TextFilter::Wildcard(p) => wildcard_match(p, name_lower.as_bytes()),
        }
    }
}

/// Several name patterns separated by `;` (`*.jpg; *.png`), for "Select by pattern": an item matches if any of
/// them does. Each one follows [`TextFilter`] (wildcards match the whole name, plain text is a substring).
pub struct NamePatterns(Vec<TextFilter>);

impl NamePatterns {
    /// `None` when `text` holds no pattern.
    pub fn new(text: &str) -> Option<Self> {
        let parts: Vec<TextFilter> = text.split(';').filter_map(TextFilter::new).collect();
        (!parts.is_empty()).then_some(NamePatterns(parts))
    }

    /// `name_lower` must be lowercase (see [`Listing::lower`]).
    pub fn matches(&self, name_lower: &str) -> bool {
        self.0.iter().any(|p| p.matches(name_lower))
    }
}

/// Length of the UTF-8 character starting with byte `b`.
fn char_len(b: u8) -> usize {
    match b {
        0xF0.. => 4,
        0xE0.. => 3,
        0xC0.. => 2,
        _ => 1,
    }
}

/// Iterative `*` / `?` matcher with a single backtracking point (linear in practice). `?` matches one
/// character, also a multi-byte one.
pub fn wildcard_match(pattern: &[u8], text: &[u8]) -> bool {
    let (mut p, mut t) = (0, 0);
    let (mut star, mut mark) = (usize::MAX, 0);
    while t < text.len() {
        if p < pattern.len() && pattern[p] == b'?' {
            p += 1;
            t += char_len(text[t]);
        } else if p < pattern.len() && pattern[p] == text[t] {
            p += 1;
            t += 1;
        } else if p < pattern.len() && pattern[p] == b'*' {
            star = p;
            mark = t;
            p += 1;
        } else if star != usize::MAX {
            p = star + 1;
            mark += char_len(text[mark]);
            t = mark;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == b'*' {
        p += 1;
    }
    p == pattern.len() && t == text.len()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MinSize {
    #[default]
    Any,
    OneMb,
    HundredMb,
    OneGb,
}

impl MinSize {
    pub fn bytes(self) -> u64 {
        match self {
            MinSize::Any => 0,
            MinSize::OneMb => 1 << 20,
            MinSize::HundredMb => 100 << 20,
            MinSize::OneGb => 1 << 30,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Age {
    #[default]
    Any,
    Today,
    /// Since Monday 00:00 local time.
    ThisWeek,
    /// Since the 1st of the month.
    ThisMonth,
    /// Since January 1st.
    ThisYear,
}

impl Age {
    /// Earliest modification time (Unix seconds) that passes, computed from local midnight of `today`.
    pub fn cutoff(self, today: NaiveDate) -> Option<i64> {
        let start = match self {
            Age::Any => return None,
            Age::Today => today,
            Age::ThisWeek => today - chrono::Days::new(today.weekday().num_days_from_monday().into()),
            Age::ThisMonth => today.with_day(1)?,
            Age::ThisYear => today.with_ordinal(1)?,
        };
        let midnight = start.and_hms_opt(0, 0, 0)?;
        Local.from_local_datetime(&midnight).earliest().map(|t| t.timestamp())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    Any,
    Files,
    Folders,
}

/// Quick filter chips. Reset when the folder changes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct QuickFilter {
    pub min_size: MinSize,
    pub age: Age,
    pub kind: Kind,
    /// Lowercase extension without the dot; folders have none.
    pub extension: Option<String>,
    /// Chips of plugins' columns: only items with these marks (one per column). The UI applies them – [`Filter`]
    /// knows no marks.
    pub marks: Vec<MarkFilter>,
}

/// A plugin column's chip: the column's settings key, its plugin, the chosen value and its label (the chip's text).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MarkFilter {
    pub column: String,
    pub plugin: String,
    pub value: MarkValue,
    pub label: String,
}

/// What a plugin column's chip keeps: items with a mark, or items with a cell text in the column.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum MarkValue {
    /// The mark's id.
    Mark(String),
    /// The column's id (without the plugin) and the text.
    Cell { column: String, text: String },
}

impl QuickFilter {
    pub fn is_empty(&self) -> bool {
        *self == QuickFilter::default()
    }
}

/// All active filters, compiled once per change of the filter text or chips.
pub struct Filter {
    text: Option<TextFilter>,
    min_size: u64,
    modified_since: Option<i64>,
    kind: Kind,
    ext_id: Option<u16>,
    /// The requested extension does not occur in this listing: nothing matches.
    ext_missing: bool,
}

impl Filter {
    pub fn new(l: &Listing, text: &str, quick: &QuickFilter) -> Self {
        let ext_id = quick
            .extension
            .as_deref()
            .map(|e| (0..l.extensions().len() as u16).find(|&id| l.extensions().name(id) == e));
        Self {
            text: TextFilter::new(text),
            min_size: quick.min_size.bytes(),
            modified_since: quick.age.cutoff(Local::now().date_naive()),
            kind: quick.kind,
            ext_id: ext_id.flatten(),
            ext_missing: matches!(ext_id, Some(None)),
        }
    }

    /// True if no filter is active.
    pub fn is_pass_all(&self) -> bool {
        self.text.is_none()
            && self.min_size == 0
            && self.modified_since.is_none()
            && self.kind == Kind::Any
            && self.ext_id.is_none()
            && !self.ext_missing
    }

    pub fn matches(&self, l: &Listing, i: usize) -> bool {
        let item = l.item(i);
        if self.ext_missing
            || item.size < self.min_size
            || self.modified_since.is_some_and(|since| item.modified < since)
            || self.ext_id.is_some_and(|id| item.ext_id != id || item.is_dir())
        {
            return false;
        }
        match self.kind {
            Kind::Files if item.is_dir() => return false,
            Kind::Folders if !item.is_dir() => return false,
            _ => {}
        }
        self.text.as_ref().is_none_or(|t| t.matches(l.lower(i)))
    }
}

/// Keeps the order of `order` and returns only the indices that pass `filter`.
pub fn filter_indices(l: &Listing, order: &[u32], filter: &Filter) -> Vec<u32> {
    if filter.is_pass_all() {
        return order.to_vec();
    }
    if order.len() >= PARALLEL_THRESHOLD {
        order.par_iter().copied().filter(|&i| filter.matches(l, i as usize)).collect()
    } else {
        order.iter().copied().filter(|&i| filter.matches(l, i as usize)).collect()
    }
}

/// The `n` most frequent file extensions (count descending, then alphabetical) for the "File type" chip.
pub fn top_extensions(l: &Listing, n: usize) -> Vec<(String, usize)> {
    let mut counts = vec![0usize; l.extensions().len()];
    for item in l.items().iter().filter(|it| !it.is_dir()) {
        counts[item.ext_id as usize] += 1;
    }
    let mut top: Vec<(String, usize)> = counts
        .iter()
        .enumerate()
        .filter(|&(id, &c)| id != 0 && c > 0)
        .map(|(id, &c)| (l.extensions().name(id as u16).to_owned(), c))
        .collect();
    top.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    top.truncate(n);
    top
}

#[cfg(test)]
#[path = "filter_tests.rs"]
mod tests;
