//! The zones of a level: which group a file belongs to, each group with platforms of its
//! own, their tint and a sign with its name. While the list is grouped ("Group by") the zones are its groups; otherwise
//! they follow the tab's sort key: sorted by name the first letters, by a date the years, by type the extensions, by
//! size the size classes of "Group by" (Tiny up to 16 KB, Small up to 1 MB, …); by type and size
//! folders form a group of their own.

use chrono::TimeZone;
use filemar_core::settings::ColumnId;
use filemar_fs::listing::{DateKind, ExtId, GroupHead, GroupLabel, ItemIx, Listing, Row, SizeGroup};
use filemar_fs::time::Timestamp;
use filemar_view::columns;

/// What a zone is named after, as its sign says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ZoneName {
    /// No groups (sorted by tags or a comparison, and not grouped).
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
    /// A group of "Group by", by its head's label.
    Group(GroupLabel),
}

impl ZoneName {
    /// Whether the level shows the name: folders lie among themselves in their tunnels, so theirs says nothing.
    pub(super) fn has_sign(self) -> bool {
        match self {
            ZoneName::None | ZoneName::Folders => false,
            ZoneName::Letter(_)
            | ZoneName::Digits
            | ZoneName::Symbols
            | ZoneName::Year(_)
            | ZoneName::NoDate
            | ZoneName::Ext(_)
            | ZoneName::Size(_)
            | ZoneName::Group(_) => true,
        }
    }
}

/// The first and the last year told apart.
const FIRST_YEAR: i32 = 1970;
const LAST_YEAR: i32 = 2200;

/// Which of a file's dates the years are of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ZoneDate {
    Kind(DateKind),
    /// When the file's attributes changed last.
    Changed,
}

impl ZoneDate {
    /// The date column `key` shows, if it is one.
    fn of_column(key: ColumnId) -> Option<ZoneDate> {
        [
            (ColumnId::MODIFIED, ZoneDate::Kind(DateKind::Modified)),
            (ColumnId::CREATED, ZoneDate::Kind(DateKind::Created)),
            (ColumnId::ACCESSED, ZoneDate::Kind(DateKind::Accessed)),
            (ColumnId::CHANGED, ZoneDate::Changed),
        ]
        .into_iter()
        .find_map(|(column, date)| (column == key).then_some(date))
    }
}

/// How the files are grouped into zones.
enum Rule {
    /// By the groups of "Group by": the row each group starts at and its label, in the list's order.
    Groups(Vec<(Row, GroupLabel)>),
    /// By the first letter of the name.
    Names,
    /// By the local year of a date: `starts` holds the start of each year from [`FIRST_YEAR`] on, in Unix seconds
    /// (the search key of [`Timestamp::unix`]).
    Years {
        date: ZoneDate,
        starts: Vec<i64>,
    },
    Types,
    Sizes,
    /// No groups.
    Ungrouped,
}

/// Names the zones of one list order; the start of every local year is worked out once, so a large folder costs a
/// binary search per item instead of a time zone conversion.
pub(crate) struct Zoning {
    rule: Rule,
}

impl Zoning {
    /// The zones of a list grouped into `heads` ("Group by"), or, while it is not grouped, sorted by column `key`; a
    /// column without groups of its own leaves the list ungrouped.
    pub(crate) fn new(key: ColumnId, heads: &[GroupHead]) -> Self {
        let rule = if !heads.is_empty() {
            Rule::Groups(heads.iter().map(|h| (h.first_row, h.label)).collect())
        } else if key == ColumnId::NAME {
            Rule::Names
        } else if key == ColumnId::SIZE {
            Rule::Sizes
        } else if key == columns::TYPE.id {
            Rule::Types
        } else if let Some(date) = ZoneDate::of_column(key) {
            years(date)
        } else {
            Rule::Ungrouped
        };
        Zoning { rule }
    }

    /// The zone of item `i` of `l`, shown at row `pos`.
    pub(crate) fn name(&self, l: &Listing, pos: Row, i: ItemIx) -> ZoneName {
        let it = &l[i];
        match &self.rule {
            // A collapsed group starts at the row of the group after it: the last group starting at or before the
            // row is the one the row shows.
            Rule::Groups(starts) => match starts.partition_point(|&(first, _)| first <= pos) {
                0 => ZoneName::None,
                k => ZoneName::Group(starts[k - 1].1),
            },
            Rule::Names => match l.name(i).chars().next() {
                Some(c) if c.is_alphabetic() => ZoneName::Letter(c.to_uppercase().next().unwrap_or(c)),
                Some(c) if c.is_ascii_digit() => ZoneName::Digits,
                _ => ZoneName::Symbols,
            },
            Rule::Years { date, starts } => {
                let t = match date {
                    ZoneDate::Kind(DateKind::Modified) => it.modified,
                    ZoneDate::Kind(DateKind::Created) => it.created,
                    ZoneDate::Kind(DateKind::Accessed) => l.accessed(i),
                    ZoneDate::Changed => l.changed(i),
                };
                year(starts, t)
            }
            Rule::Types | Rule::Sizes if it.is_dir() => ZoneName::Folders,
            Rule::Types => ZoneName::Ext(it.ext_id),
            Rule::Sizes => ZoneName::Size(SizeGroup::of(it.size)),
            Rule::Ungrouped => ZoneName::None,
        }
    }
}

/// The rule that groups by the year of `date`.
fn years(date: ZoneDate) -> Rule {
    let start = |y| chrono::Local.with_ymd_and_hms(y, 1, 1, 0, 0, 0).earliest().map_or(i64::MIN, |d| d.timestamp());
    Rule::Years { date, starts: (FIRST_YEAR..=LAST_YEAR).map(start).collect() }
}

/// The year `t` lies in, by the years' `starts`.
fn year(starts: &[i64], t: Option<Timestamp>) -> ZoneName {
    let Some(t) = t else { return ZoneName::NoDate };
    match starts.partition_point(|&s| s <= t.unix()) {
        0 => ZoneName::NoDate,
        k => ZoneName::Year(FIRST_YEAR + k as i32 - 1),
    }
}
