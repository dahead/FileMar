//! Filtering on index vectors: the text filter plus the quick filters (size, age, kind, extension),
//! all AND-combined. The order of the input index vector is kept.

use super::{Ext, ExtId, ItemIx, Listing};
use crate::tags::TagId;
use crate::time::Timestamp;
use chrono::{Datelike, Local, NaiveDate};
use filemar_i18n::{Choice, tr_mark};
use serde::{Deserialize, Serialize};

/// One name pattern: with `*` or `?` it is a wildcard pattern matched against the whole name, otherwise a substring.
/// Always case-insensitive; surrounding spaces are ignored.
#[derive(Clone)]
enum TextFilter {
    Substring(Box<memchr::memmem::Finder<'static>>),
    Wildcard(Vec<u8>),
}

impl TextFilter {
    /// `None` for an empty pattern (it does not count).
    fn new(text: &str) -> Option<Self> {
        // Per character, as the listing lowercases names (`str::to_lowercase` would turn a final Σ into ς).
        let lower: String = text.trim().chars().flat_map(char::to_lowercase).collect();
        if lower.is_empty() {
            None
        } else if lower.contains(['*', '?']) {
            Some(TextFilter::Wildcard(lower.into_bytes()))
        } else {
            Some(TextFilter::Substring(Box::new(memchr::memmem::Finder::new(lower.as_bytes()).into_owned())))
        }
    }

    /// `name_lower` must be lowercase (see [`Listing::lower`]).
    fn matches(&self, name_lower: &str) -> bool {
        match self {
            TextFilter::Substring(f) => f.find(name_lower.as_bytes()).is_some(),
            TextFilter::Wildcard(p) => wildcard_match(p, name_lower.as_bytes()),
        }
    }
}

/// Name patterns separated by `;` (`*.jpg; *.png`), as the search box, the filter field, "Select by pattern" and
/// saved searches take them: an item matches if any of them does. Each one follows [`TextFilter`] (wildcards match
/// the whole name, plain text is a substring); empty parts do not count. Two are equal when typed the same.
#[derive(Clone)]
pub struct NamePatterns {
    /// The text as typed, without surrounding spaces.
    text: String,
    parts: Vec<TextFilter>,
}

impl NamePatterns {
    /// `None` when `text` holds no pattern.
    pub fn new(text: &str) -> Option<Self> {
        let parts: Vec<TextFilter> = text.split(';').filter_map(TextFilter::new).collect();
        (!parts.is_empty()).then(|| NamePatterns { text: text.trim().to_owned(), parts })
    }

    /// The patterns as typed (to offer them again).
    pub fn text(&self) -> &str {
        &self.text
    }

    /// `name_lower` must be lowercase (see [`Listing::lower`]).
    pub fn matches(&self, name_lower: &str) -> bool {
        self.parts.iter().any(|p| p.matches(name_lower))
    }
}

impl PartialEq for NamePatterns {
    fn eq(&self, other: &Self) -> bool {
        self.text == other.text
    }
}

impl Eq for NamePatterns {}

impl std::fmt::Debug for NamePatterns {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("NamePatterns").field(&self.text).finish()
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
pub(crate) fn wildcard_match(pattern: &[u8], text: &[u8]) -> bool {
    let (mut p, mut t) = (0, 0);
    // The last `*` passed and the text position it matched up to: where a mismatch goes back to.
    let mut back: Option<(usize, usize)> = None;
    while t < text.len() {
        // `*` first: a name may contain `*` itself (legal on Linux), which must not end the wildcard.
        if p < pattern.len() && pattern[p] == b'*' {
            back = Some((p, t));
            p += 1;
        } else if p < pattern.len() && pattern[p] == b'?' {
            p += 1;
            t += char_len(text[t]);
        } else if p < pattern.len() && pattern[p] == text[t] {
            p += 1;
            t += 1;
        } else if let Some((star, mark)) = back {
            let mark = mark + char_len(text[mark]);
            back = Some((star, mark));
            p = star + 1;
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
    /// Earliest modification time that passes, computed from local midnight of `today`.
    pub(crate) fn cutoff(self, today: NaiveDate) -> Option<Timestamp> {
        let start = match self {
            Age::Any => return None,
            Age::Today => today,
            Age::ThisWeek => today - chrono::Days::new(today.weekday().num_days_from_monday().into()),
            Age::ThisMonth => today.with_day(1)?,
            Age::ThisYear => today.with_ordinal(1)?,
        };
        crate::listing::datetime::local_day_start(start)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    Any,
    Files,
    Folders,
}

/// Worded for a choice of its own; the quick filter chip words "any kind" in its own way.
impl Choice for Kind {
    const ALL: &'static [Self] = &[Kind::Any, Kind::Files, Kind::Folders];

    fn label(self) -> &'static str {
        match self {
            Kind::Any => tr_mark!("saved_search.kind_any"),
            Kind::Files => tr_mark!("find.files_only"),
            Kind::Folders => tr_mark!("find.folders_only"),
        }
    }
}

/// Quick filter chips. Reset when the folder changes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct QuickFilter {
    pub min_size: MinSize,
    pub age: Age,
    pub kind: Kind,
    /// Only files with this extension (folders have none).
    pub extension: Option<Ext>,
    /// Only items carrying this tag. [`Filter`] leaves it to the UI, which knows the items' tags.
    pub tag: Option<TagId>,
}

impl QuickFilter {
    pub fn is_empty(&self) -> bool {
        *self == QuickFilter::default()
    }
}

/// All active filters, compiled once per change of the filter text or chips.
pub struct Filter {
    text: Option<NamePatterns>,
    min_size: u64,
    modified_since: Option<Timestamp>,
    kind: Kind,
    ext: ExtFilter,
}

/// Which files the type chip lets through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExtFilter {
    Any,
    Only(ExtId),
    /// The requested extension does not occur in the listing: nothing matches.
    NoneInListing,
}

impl Filter {
    /// The filter of `text` (none: the names are not filtered) and the `quick` filters over the items of `l`.
    pub fn new(l: &Listing, text: Option<&str>, quick: &QuickFilter) -> Self {
        let ext = match &quick.extension {
            None => ExtFilter::Any,
            Some(ext) => l.extensions().find(ext).map_or(ExtFilter::NoneInListing, ExtFilter::Only),
        };
        Self {
            text: text.and_then(NamePatterns::new),
            min_size: quick.min_size.bytes(),
            modified_since: quick.age.cutoff(Local::now().date_naive()),
            kind: quick.kind,
            ext,
        }
    }

    /// True if no filter is active.
    pub fn is_pass_all(&self) -> bool {
        self.text.is_none()
            && self.min_size == 0
            && self.modified_since.is_none()
            && self.kind == Kind::Any
            && self.ext == ExtFilter::Any
    }

    pub fn matches(&self, l: &Listing, i: ItemIx) -> bool {
        let item = &l[i];
        let ext_passes = match self.ext {
            ExtFilter::Any => true,
            ExtFilter::Only(id) => item.ext_id == Some(id) && !item.is_dir(),
            ExtFilter::NoneInListing => false,
        };
        if !ext_passes
            || item.size < self.min_size
            || self.modified_since.is_some_and(|since| item.modified.is_none_or(|m| m < since))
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

/// An extension and how many files of a list have it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtCount {
    pub ext: Ext,
    pub count: usize,
}

/// The `n` most frequent file extensions (count descending, then alphabetical) for the "File type" chip.
pub fn top_extensions(l: &Listing, n: usize) -> Vec<ExtCount> {
    let mut counts = l.extensions().table(0usize);
    for item in l.items().iter().filter(|it| !it.is_dir()) {
        counts[item.ext_id] += 1;
    }
    let mut top: Vec<ExtCount> = l
        .extensions()
        .iter()
        .map(|(id, ext)| ExtCount { ext: ext.clone(), count: counts[Some(id)] })
        .filter(|e| e.count > 0)
        .collect();
    top.sort_unstable_by(|a, b| b.count.cmp(&a.count).then_with(|| a.ext.cmp(&b.ext)));
    top.truncate(n);
    top
}
