//! The signposts of a level: which sort group an item belongs to, by the tab's sort key. Sorted by name the groups
//! are first letters, by a date the years, by type the extensions, by size the size classes of "Group by" (Tiny up
//! to 16 KB, Small up to 1 MB, …); folders form a group of their own wherever the sort puts them together.

use chrono::TimeZone;
use filemar_core::settings::ColumnId;
use filemar_fs::listing::{DateKind, ExtId, ItemIx, Listing, SizeGroup};
use filemar_fs::time::Timestamp;
use filemar_view::columns;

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
    /// The size class.
    Size(SizeGroup),
}

/// The first and the last year told apart.
const FIRST_YEAR: i32 = 1970;
const LAST_YEAR: i32 = 2200;

/// Which of a file's dates the years are of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SignDate {
    Kind(DateKind),
    /// When the file's attributes changed last.
    Changed,
}

impl SignDate {
    /// The date column `key` shows, if it is one.
    fn of_column(key: ColumnId) -> Option<SignDate> {
        [
            (ColumnId::MODIFIED, SignDate::Kind(DateKind::Modified)),
            (ColumnId::CREATED, SignDate::Kind(DateKind::Created)),
            (ColumnId::ACCESSED, SignDate::Kind(DateKind::Accessed)),
            (ColumnId::CHANGED, SignDate::Changed),
        ]
        .into_iter()
        .find_map(|(column, date)| (column == key).then_some(date))
    }
}

/// How a sort key groups the files.
enum Rule {
    /// By the first letter of the name.
    Names,
    /// By the local year of a date: `starts` holds the start of each year from [`FIRST_YEAR`] on, in Unix seconds
    /// (the search key of [`Timestamp::unix`]).
    Years {
        date: SignDate,
        starts: Vec<i64>,
    },
    Types,
    Sizes,
    /// No groups.
    Ungrouped,
}

/// Names the groups of one sort key; the start of every local year is worked out once, so a large folder costs a
/// binary search per item instead of a time zone conversion.
pub(crate) struct Signer {
    rule: Rule,
}

impl Signer {
    /// The signs of a list sorted by column `key`; a column without groups of its own leaves the list ungrouped.
    pub(crate) fn new(key: ColumnId) -> Self {
        let rule = if key == ColumnId::NAME {
            Rule::Names
        } else if key == ColumnId::SIZE {
            Rule::Sizes
        } else if key == columns::TYPE.id {
            Rule::Types
        } else if let Some(date) = SignDate::of_column(key) {
            years(date)
        } else {
            Rule::Ungrouped
        };
        Signer { rule }
    }

    /// The group of item `i` of `l`.
    pub(crate) fn sign(&self, l: &Listing, i: ItemIx) -> Sign {
        let it = &l[i];
        match &self.rule {
            Rule::Names if it.is_dir() => Sign::Folders,
            Rule::Names => match l.name(i).chars().next() {
                Some(c) if c.is_alphabetic() => Sign::Letter(c.to_uppercase().next().unwrap_or(c)),
                Some(c) if c.is_ascii_digit() => Sign::Digits,
                _ => Sign::Symbols,
            },
            Rule::Years { date, starts } => {
                let t = match date {
                    SignDate::Kind(DateKind::Modified) => it.modified,
                    SignDate::Kind(DateKind::Created) => it.created,
                    SignDate::Kind(DateKind::Accessed) => l.accessed(i),
                    SignDate::Changed => l.changed(i),
                };
                year(starts, t)
            }
            Rule::Types | Rule::Sizes if it.is_dir() => Sign::Folders,
            Rule::Types => Sign::Ext(it.ext_id),
            Rule::Sizes => Sign::Size(SizeGroup::of(it.size)),
            Rule::Ungrouped => Sign::None,
        }
    }
}

/// The rule that groups by the year of `date`.
fn years(date: SignDate) -> Rule {
    let start = |y| chrono::Local.with_ymd_and_hms(y, 1, 1, 0, 0, 0).earliest().map_or(i64::MIN, |d| d.timestamp());
    Rule::Years { date, starts: (FIRST_YEAR..=LAST_YEAR).map(start).collect() }
}

/// The year `t` lies in, by the years' `starts`.
fn year(starts: &[i64], t: Option<Timestamp>) -> Sign {
    let Some(t) = t else { return Sign::NoDate };
    match starts.partition_point(|&s| s <= t.unix()) {
        0 => Sign::NoDate,
        k => Sign::Year(FIRST_YEAR + k as i32 - 1),
    }
}
