//! The criteria of a saved search, compiled once per run, and the run itself: a walk below the folder that checks
//! every entry against the criteria, then (with a content text) the full-text search of the files that passed.

use super::definition::{Modified, Period, SavedSearch, SizeLimit};
use crate::control::Control;
use crate::listing::DirReader;
use crate::listing::ItemMeta;
use crate::listing::{Kind, TextFilter};
use crate::path::LocalPath;
use crate::search::{SearchOptions, content_search_where, walk};
use crate::time::Timestamp;
use chrono::{DateTime, Local, Months, NaiveDate};
use std::ffi::OsStr;

/// A hit of a saved search: its folder, its name, its metadata and, for a content search, the number and text of
/// its first matching line.
#[derive(Clone, Copy, Debug)]
pub struct Hit<'a> {
    pub dir: &'a LocalPath,
    pub name: &'a OsStr,
    pub meta: ItemMeta,
    pub line: Option<(usize, &'a str)>,
}

/// The criteria of a [`SavedSearch`], ready to test entries.
pub(crate) struct Criteria {
    name: Option<TextFilter>,
    extensions: Vec<String>,
    /// The file sizes that match; with one set, folders (whose size is not known while walking) do not match.
    size: Option<SizeRange>,
    modified: TimeRange,
    kind: Kind,
}

/// File sizes from `min` up to `max`, both included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SizeRange {
    min: u64,
    /// `None`: no upper limit.
    max: Option<u64>,
}

impl SizeRange {
    /// The range between the limits, `None` without either.
    fn between(min: Option<SizeLimit>, max: Option<SizeLimit>) -> Option<Self> {
        if min.is_none() && max.is_none() {
            return None;
        }
        Some(SizeRange { min: min.map_or(0, SizeLimit::bytes), max: max.map(SizeLimit::bytes) })
    }

    fn contains(self, size: u64) -> bool {
        size >= self.min && self.max.is_none_or(|max| size <= max)
    }
}

/// Times from `since` (included) until `until` (excluded); a limit left out is no limit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct TimeRange {
    since: Option<Timestamp>,
    until: Option<Timestamp>,
}

impl TimeRange {
    /// Whether `time` lies in the range; an unknown time is older than any limit.
    fn contains(self, time: Option<Timestamp>) -> bool {
        self.since.is_none_or(|s| time.is_some_and(|t| t >= s)) && self.until.is_none_or(|u| time.is_none_or(|t| t < u))
    }
}

impl Criteria {
    /// Compiles `search`'s criteria; relative date ranges count back from `now`.
    pub(super) fn new(search: &SavedSearch, now: DateTime<Local>) -> Self {
        Self {
            name: TextFilter::new(&search.name_pattern),
            extensions: super::definition::parse_extensions(&search.extensions),
            size: SizeRange::between(search.min_size, search.max_size),
            modified: date_range(&search.modified, now),
            kind: search.kind,
        }
    }

    /// Whether an entry matches; `lower` is a buffer for its lowercase name.
    pub(super) fn matches(&self, name: &OsStr, meta: &ItemMeta, lower: &mut String) -> bool {
        let dir = meta.kind.is_folder();
        match self.kind {
            Kind::Files if dir => return false,
            Kind::Folders if !dir => return false,
            _ => {}
        }
        if dir && (self.size.is_some() || !self.extensions.is_empty()) {
            return false;
        }
        if !dir && self.size.is_some_and(|range| !range.contains(meta.size)) {
            return false;
        }
        if !self.modified.contains(meta.modified) {
            return false;
        }
        if self.name.is_none() && self.extensions.is_empty() {
            return true;
        }
        lower.clear();
        lower.extend(name.to_string_lossy().chars().flat_map(char::to_lowercase));
        if !self.extensions.is_empty() {
            let ext = match lower.rfind('.') {
                Some(p) if p > 0 => &lower[p + 1..],
                _ => return false,
            };
            if !self.extensions.iter().any(|e| e == ext) {
                return false;
            }
        }
        self.name.as_ref().is_none_or(|f| f.matches(lower))
    }
}

/// A typed date: `YYYY-MM-DD` or `DD.MM.YYYY`.
pub fn parse_date(text: &str) -> Option<NaiveDate> {
    let text = text.trim();
    NaiveDate::parse_from_str(text, "%Y-%m-%d").or_else(|_| NaiveDate::parse_from_str(text, "%d.%m.%Y")).ok()
}

/// The modification time range of `modified`; a limit before the earliest time chrono knows is no limit.
fn date_range(modified: &Modified, now: DateTime<Local>) -> TimeRange {
    let back = |count: u32, unit: Period| -> Option<Timestamp> {
        let earlier = match unit {
            Period::Days => now.checked_sub_signed(chrono::TimeDelta::days(count.into())),
            Period::Weeks => now.checked_sub_signed(chrono::TimeDelta::weeks(count.into())),
            Period::Months => now.checked_sub_months(Months::new(count)),
            Period::Years => now.checked_sub_months(Months::new(count.saturating_mul(12))),
        };
        earlier.and_then(|t| Timestamp::from_unix(t.timestamp()))
    };
    match modified {
        Modified::Any => TimeRange::default(),
        Modified::Within { count, unit } => TimeRange { since: back(*count, *unit), until: None },
        Modified::OlderThan { count, unit } => TimeRange { since: None, until: back(*count, *unit) },
        Modified::Between { from, to } => TimeRange {
            since: parse_date(from).and_then(crate::listing::local_day_start),
            until: parse_date(to).and_then(|d| d.succ_opt()).and_then(crate::listing::local_day_start),
        },
    }
}

/// Searches below `search.folder` for entries matching its criteria (and containing its content text). Hits arrive
/// in `on_hit`, from worker threads for a content search; `progress` gets each folder as the walk enters it. Stops
/// after `max_results` hits; returns their number.
pub fn run(
    search: &SavedSearch,
    reader: &dyn DirReader,
    max_results: usize,
    control: &Control,
    progress: &mut dyn FnMut(&LocalPath),
    on_hit: &(dyn Fn(Hit<'_>) + Sync),
) -> usize {
    let criteria = Criteria::new(search, Local::now());
    let root = LocalPath::stored(&search.folder);
    let options = SearchOptions { recursive: search.subfolders, include_hidden: search.hidden, max_results };
    let mut lower = String::new();
    // The walk hands every entry of a folder the same path: a new address or length means a new folder.
    let mut last = (0usize, 0usize);
    let mut entered = move |dir: &LocalPath| {
        let key = (dir.as_os_str().as_encoded_bytes().as_ptr() as usize, dir.as_os_str().len());
        if key != last {
            last = key;
            progress(dir);
        }
    };
    if search.content.trim().is_empty() {
        let mut hits = 0;
        walk(&root, reader, &options, control, &mut |dir, name, meta| {
            entered(dir);
            if criteria.matches(name, meta, &mut lower) {
                hits += 1;
                on_hit(Hit { dir, name, meta: *meta, line: None });
            }
            hits < max_results
        });
        return hits;
    }
    let mut accept = |dir: &LocalPath, name: &OsStr, meta: &ItemMeta| {
        entered(dir);
        criteria.matches(name, meta, &mut lower)
    };
    content_search_where(&root, &search.content, reader, &options, control, &mut accept, &|hit| {
        let (Some(dir), Some(name)) = (hit.path.folder(), hit.path.file_name()) else { return };
        on_hit(Hit { dir: &dir, name, meta: hit.meta, line: Some((hit.line, &hit.snippet)) });
    })
}
