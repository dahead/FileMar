//! The signposts of a level: which sort group an item belongs to, by the tab's sort key. Sorted by name the groups
//! are first letters, by a date the years, by type the extensions, by size the size classes of "Group by" (Tiny up
//! to 16 KB, Small up to 1 MB, …); folders form a group of their own wherever the sort puts them together.

use chrono::TimeZone;
use filemar_fs::listing::SortKey;
use filemar_fs::listing::{ExtId, ItemIx, Listing};
use filemar_fs::time::Timestamp;

/// A sort group, as a signpost names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Sign {
    /// No groups (sorted by tags or a comparison).
    None,
    Folders,
    /// The upper-case first letter of the name.
    Letter(char),
    /// Names starting with a digit.
    Digits,
    /// Names starting with anything else.
    Symbols,
    /// The local year of a date.
    Year(i32),
    /// A date before 1970 or none at all.
    NoDate,
    /// The listing's extension (`None`: files without one).
    Ext(Option<ExtId>),
    /// The size class: an index of [`filemar_fs::listing::SIZE_GROUPS`].
    Size(u8),
}

/// The first and the last year told apart.
const FIRST_YEAR: i32 = 1970;
const LAST_YEAR: i32 = 2200;

/// Names the groups of one sort key; the start of every local year is worked out once, so a large folder costs a
/// binary search per item instead of a time zone conversion.
pub(crate) struct Signer {
    key: SortKey,
    /// The start of each year from [`FIRST_YEAR`] on, in Unix seconds (the search key of [`Timestamp::unix`]).
    years: Vec<i64>,
}

impl Signer {
    pub(crate) fn new(key: SortKey) -> Self {
        let dated = matches!(key, SortKey::Modified | SortKey::Created | SortKey::Accessed | SortKey::Changed);
        let years = if dated {
            (FIRST_YEAR..=LAST_YEAR)
                .map(|y| {
                    chrono::Local.with_ymd_and_hms(y, 1, 1, 0, 0, 0).earliest().map_or(i64::MIN, |d| d.timestamp())
                })
                .collect()
        } else {
            Vec::new()
        };
        Signer { key, years }
    }

    fn year(&self, t: Option<Timestamp>) -> Sign {
        let Some(t) = t else { return Sign::NoDate };
        match self.years.partition_point(|&s| s <= t.unix()) {
            0 => Sign::NoDate,
            k => Sign::Year(FIRST_YEAR + k as i32 - 1),
        }
    }

    /// The group of item `i` of `l`.
    pub(crate) fn sign(&self, l: &Listing, i: ItemIx) -> Sign {
        let it = &l[i];
        match self.key {
            SortKey::Name if it.is_dir() => Sign::Folders,
            SortKey::Name => match l.name(i).chars().next() {
                Some(c) if c.is_alphabetic() => Sign::Letter(c.to_uppercase().next().unwrap_or(c)),
                Some(c) if c.is_ascii_digit() => Sign::Digits,
                _ => Sign::Symbols,
            },
            SortKey::Modified => self.year(it.modified),
            SortKey::Created => self.year(it.created),
            SortKey::Accessed => self.year(l.accessed(i)),
            SortKey::Changed => self.year(l.changed(i)),
            SortKey::Type | SortKey::Size if it.is_dir() => Sign::Folders,
            SortKey::Type => Sign::Ext(it.ext_id),
            SortKey::Size => Sign::Size(filemar_fs::listing::size_group(it.size) as u8),
            SortKey::Compare | SortKey::Tags => Sign::None,
        }
    }
}
