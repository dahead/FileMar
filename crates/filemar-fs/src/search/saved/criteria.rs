//! The criteria of a saved search, compiled once per run, and the run itself: a walk below the folder that checks
//! every entry against the criteria, then (with a content text) the full-text search of the files that passed.

use super::definition::{Modified, Period, SavedSearch};
use crate::control::Control;
use crate::listing::DirReader;
use crate::listing::{ATTR_DIRECTORY, ItemMeta};
use crate::listing::{Kind, TextFilter};
use crate::search::{SearchOptions, content_search_where, walk};
use crate::time::Timestamp;
use chrono::{DateTime, Local, Months, NaiveDate};
use std::ffi::OsStr;
use std::path::Path;

/// A hit of a saved search: its folder, its name, its metadata and, for a content search, the number and text of
/// its first matching line.
#[derive(Clone, Copy, Debug)]
pub struct Hit<'a> {
    pub dir: &'a Path,
    pub name: &'a OsStr,
    pub meta: ItemMeta,
    pub line: Option<(usize, &'a str)>,
}

/// The criteria of a [`SavedSearch`], ready to test entries.
pub(crate) struct Criteria {
    name: Option<TextFilter>,
    extensions: Vec<String>,
    min_size: u64,
    max_size: u64,
    /// Any size limit set: folders (whose size is not known while walking) do not match.
    sized: bool,
    /// Modification time range: from (included) … until (excluded).
    since: Option<Timestamp>,
    until: Option<Timestamp>,
    kind: Kind,
}

impl Criteria {
    /// Compiles `search`'s criteria; relative date ranges count back from `now`.
    pub(super) fn new(search: &SavedSearch, now: DateTime<Local>) -> Self {
        let (since, until) = date_range(&search.modified, now);
        Self {
            name: TextFilter::new(&search.name_pattern),
            extensions: super::definition::parse_extensions(&search.extensions),
            min_size: search.min_size.map_or(0, |s| s.bytes()),
            max_size: search.max_size.map_or(u64::MAX, |s| s.bytes()),
            sized: search.min_size.is_some() || search.max_size.is_some(),
            since,
            until,
            kind: search.kind,
        }
    }

    /// Whether an entry matches; `lower` is a buffer for its lowercase name.
    pub(super) fn matches(&self, name: &OsStr, meta: &ItemMeta, lower: &mut String) -> bool {
        let dir = meta.attrs & ATTR_DIRECTORY != 0;
        match self.kind {
            Kind::Files if dir => return false,
            Kind::Folders if !dir => return false,
            _ => {}
        }
        if dir && (self.sized || !self.extensions.is_empty()) {
            return false;
        }
        if !dir && (meta.size < self.min_size || meta.size > self.max_size) {
            return false;
        }
        // An unknown time is older than any limit.
        if self.since.is_some_and(|s| meta.modified.is_none_or(|m| m < s))
            || self.until.is_some_and(|u| meta.modified.is_some_and(|m| m >= u))
        {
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

/// The modification time range of `modified` (from included, until excluded); a limit before the earliest time
/// chrono knows is no limit.
fn date_range(modified: &Modified, now: DateTime<Local>) -> (Option<Timestamp>, Option<Timestamp>) {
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
        Modified::Any => (None, None),
        Modified::Within { count, unit } => (back(*count, *unit), None),
        Modified::OlderThan { count, unit } => (None, back(*count, *unit)),
        Modified::Between { from, to } => {
            let from = parse_date(from).and_then(crate::listing::local_day_start);
            let to = parse_date(to).and_then(|d| d.succ_opt()).and_then(crate::listing::local_day_start);
            (from, to)
        }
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
    progress: &mut dyn FnMut(&Path),
    on_hit: &(dyn Fn(Hit<'_>) + Sync),
) -> usize {
    let criteria = Criteria::new(search, Local::now());
    let root = Path::new(&search.folder);
    let options = SearchOptions { recursive: search.subfolders, include_hidden: search.hidden, max_results };
    let mut lower = String::new();
    // The walk hands every entry of a folder the same path: a new address or length means a new folder.
    let mut last = (0usize, 0usize);
    let mut entered = move |dir: &Path| {
        let key = (dir.as_os_str().as_encoded_bytes().as_ptr() as usize, dir.as_os_str().len());
        if key != last {
            last = key;
            progress(dir);
        }
    };
    if search.content.trim().is_empty() {
        let mut hits = 0;
        walk(root, reader, &options, control, &mut |dir, name, meta| {
            entered(dir);
            if criteria.matches(name, meta, &mut lower) {
                hits += 1;
                on_hit(Hit { dir, name, meta: *meta, line: None });
            }
            hits < max_results
        });
        return hits;
    }
    let mut accept = |dir: &Path, name: &OsStr, meta: &ItemMeta| {
        entered(dir);
        criteria.matches(name, meta, &mut lower)
    };
    content_search_where(root, &search.content, reader, &options, control, &mut accept, &|hit| {
        let (Some(dir), Some(name)) = (hit.path.parent(), hit.path.file_name()) else { return };
        on_hit(Hit { dir, name, meta: hit.meta, line: Some((hit.line, &hit.snippet)) });
    })
}
