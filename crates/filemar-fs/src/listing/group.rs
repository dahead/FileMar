//! "Group by" of the details view (Explorer): the shown items are reordered so each group stands together (a
//! stable reorder, so the sort order holds inside a group), and the groups' first rows are returned for the
//! headers. Date groups follow Explorer's wording (Today, Yesterday, Earlier this week, …), size groups its
//! thresholds (Tiny up to 16 KB, Small up to 1 MB, …).

use super::sort::FolderPlacement;
use super::{ExtId, ExtTable, ItemIx, ItemVec, Listing};
use crate::time::Timestamp;
use chrono::{Datelike, NaiveDate};
use filemar_i18n::tr_mark;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GroupBy {
    #[default]
    None,
    Type,
    Modified,
    Size,
    Created,
    Accessed,
    Changed,
    /// By the item's first tag in tag list order (`crate::tags`), items without tags last.
    Tags,
    /// By duplicate group of a compare result (`crate::compare`), unique files last; only that view uses it.
    Duplicates,
}

/// One group of the view: its first row and what its header says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupHead {
    pub first_row: u32,
    pub rows: u32,
    pub label: GroupLabel,
}

/// A group header's text: fixed (translated by the UI) or an extension ("TXT File", named by the UI).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupLabel {
    Text(&'static str),
    /// The extension of the group's files (`None`: files without one).
    Extension(Option<ExtId>),
    /// The tag at this position of the tag list.
    Tag(u8),
    /// The duplicate group with this index of a compare result.
    Duplicate(u32),
}

/// Date group names, newest first.
const DATE_GROUPS: [&str; 8] = [
    tr_mark!("common.today"),
    tr_mark!("common.yesterday"),
    tr_mark!("list.earlier_week"),
    tr_mark!("list.last_week"),
    tr_mark!("list.earlier_month"),
    tr_mark!("list.last_month"),
    tr_mark!("list.earlier_year"),
    tr_mark!("list.long_time_ago"),
];

/// Size groups (upper bound inclusive, name), smallest first; folders come last.
pub const SIZE_GROUPS: [(u64, &str); 7] = [
    (0, tr_mark!("list.empty")),
    (16 << 10, tr_mark!("list.size_tiny")),
    (1 << 20, tr_mark!("list.size_small")),
    (128 << 20, tr_mark!("list.size_medium")),
    (1 << 30, tr_mark!("list.size_large")),
    (4 << 30, tr_mark!("list.size_huge")),
    (u64::MAX, tr_mark!("list.size_gigantic")),
];

/// The index of the size group of `size` in [`SIZE_GROUPS`].
pub fn size_group(size: u64) -> usize {
    SIZE_GROUPS.iter().position(|&(max, _)| size <= max).unwrap_or(SIZE_GROUPS.len() - 1)
}

/// Start (local time) of each date group but "A long time ago", newest first; `None` for a day before the earliest
/// time chrono knows, which every known time lies after.
fn date_starts(today: NaiveDate) -> [Option<Timestamp>; 7] {
    let midnight = crate::listing::datetime::local_day_start;
    let monday = today - chrono::Days::new(today.weekday().num_days_from_monday().into());
    let month = today.with_day(1).unwrap_or(today);
    let last_month = (month - chrono::Days::new(1)).with_day(1).unwrap_or(month);
    let year = today.with_ordinal(1).unwrap_or(today);
    [
        midnight(today),
        midnight(today - chrono::Days::new(1)),
        midnight(monday),
        midnight(monday - chrono::Days::new(7)),
        midnight(month),
        midnight(last_month),
        midnight(year),
    ]
}

/// Reorders `view` (item indices of `l`) into groups (stable) and returns the groups in display order, nothing for
/// [`GroupBy::None`]; with a mark per item index: for [`GroupBy::Tags`] the tag masks (bits by tag list position), for
/// [`GroupBy::Duplicates`] the duplicate group's index + 1 (0: unique). Grouped by type, the folders' group comes
/// first or last as `folders` says, and `types` holds the group of each extension: extensions with the same type
/// name ("jpg", "jpeg") share one group, the groups ordered by type name. Without a table that fits the extensions
/// of `l` each extension is a group of its own, in alphabetical order.
pub fn group_tagged(
    l: &Listing,
    view: &mut [ItemIx],
    by: GroupBy,
    folders: FolderPlacement,
    today: NaiveDate,
    tags: &ItemVec<u64>,
    types: Option<&ExtTable<u32>>,
) -> Vec<GroupHead> {
    let starts = date_starts(today);
    let ranks: std::borrow::Cow<ExtTable<u32>> = match (by, types) {
        (GroupBy::Type, Some(types)) if types.fits(l.extensions()) => std::borrow::Cow::Borrowed(types),
        (GroupBy::Type, _) => std::borrow::Cow::Owned(l.extensions().ranks()),
        _ => std::borrow::Cow::Owned(ExtTable::default()),
    };
    // The rank of the group of item `i` (smaller first) and its label.
    let key = |i: ItemIx| -> (u32, GroupLabel) {
        let it = &l[i];
        match by {
            GroupBy::None => (0, GroupLabel::Text("")),
            GroupBy::Type if it.is_dir() => {
                let rank = if folders == FolderPlacement::Last { u32::MAX } else { 0 };
                (rank, GroupLabel::Text(tr_mark!("list.folder")))
            }
            GroupBy::Type => (1 + ranks[it.ext_id], GroupLabel::Extension(it.ext_id)),
            GroupBy::Modified | GroupBy::Created | GroupBy::Accessed | GroupBy::Changed => {
                let time = match by {
                    GroupBy::Created => it.created,
                    GroupBy::Accessed => l.accessed(i),
                    GroupBy::Changed => l.changed(i),
                    _ => it.modified,
                };
                let after = |s: Option<Timestamp>| time.is_some_and(|t| s.is_none_or(|s| t >= s));
                let g = starts.iter().position(|&s| after(s)).unwrap_or(7);
                (g as u32, GroupLabel::Text(DATE_GROUPS[g]))
            }
            GroupBy::Size if it.is_dir() => (SIZE_GROUPS.len() as u32, GroupLabel::Text(tr_mark!("common.folders"))),
            GroupBy::Tags => match tags.get(i).copied().unwrap_or(0) {
                0 => (u64::BITS, GroupLabel::Text(tr_mark!("list.no_tags"))),
                mask => (mask.trailing_zeros(), GroupLabel::Tag(mask.trailing_zeros() as u8)),
            },
            GroupBy::Duplicates => match tags.get(i).copied().unwrap_or(0) {
                0 => (u32::MAX - 1, GroupLabel::Text(tr_mark!("compare.unique_files"))),
                g => (g as u32 - 1, GroupLabel::Duplicate(g as u32 - 1)),
            },
            GroupBy::Size => {
                let g = size_group(it.size);
                (g as u32, GroupLabel::Text(SIZE_GROUPS[g].1))
            }
        }
    };
    if by == GroupBy::None || view.is_empty() {
        return Vec::new();
    }
    view.sort_by_cached_key(|&i| key(i).0);
    let mut heads: Vec<GroupHead> = Vec::new();
    let mut current = u32::MAX;
    for (row, &i) in view.iter().enumerate() {
        let (rank, label) = key(i);
        if rank != current {
            current = rank;
            heads.push(GroupHead { first_row: row as u32, rows: 0, label });
        }
        if let Some(head) = heads.last_mut() {
            head.rows += 1;
        }
    }
    heads
}
