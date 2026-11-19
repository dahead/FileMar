//! "Group by" of the details view (Explorer): the shown items are reordered so each group stands together (a
//! stable reorder, so the sort order holds inside a group), and the groups' first rows are returned for the
//! headers. Date groups follow Explorer's wording (Today, Yesterday, Earlier this week, …), size groups its
//! thresholds (Tiny up to 16 KB, Small up to 1 MB, …).

use super::Listing;
use crate::tr_mark;
use chrono::{Datelike, NaiveDate};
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
    /// By duplicate group of a compare result (`crate::compare_files`), unique files last; only that view uses it.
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
    /// The interned extension id of the group's files.
    Extension(u16),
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
const SIZE_GROUPS: [(u64, &str); 7] = [
    (0, tr_mark!("list.empty")),
    (16 << 10, tr_mark!("list.size_tiny")),
    (1 << 20, tr_mark!("list.size_small")),
    (128 << 20, tr_mark!("list.size_medium")),
    (1 << 30, tr_mark!("list.size_large")),
    (4 << 30, tr_mark!("list.size_huge")),
    (u64::MAX, tr_mark!("list.size_gigantic")),
];

/// Start (Unix seconds, local time) of each date group but "A long time ago", newest first.
fn date_starts(today: NaiveDate) -> [i64; 7] {
    let midnight = |d: NaiveDate| crate::datetime::local_day_start(d).unwrap_or(i64::MIN);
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

/// Reorders `view` into groups (stable) and returns the groups in display order. `view` holds item indices of
/// `l`; nothing happens for [`GroupBy::None`].
pub fn group(l: &Listing, view: &mut [u32], by: GroupBy, today: NaiveDate) -> Vec<GroupHead> {
    group_tagged(l, view, by, today, &[])
}

/// [`group`] with a mark per item index: for [`GroupBy::Tags`] the tag masks (bits by tag list position), for
/// [`GroupBy::Duplicates`] the duplicate group's index + 1 (0: unique).
pub fn group_tagged(l: &Listing, view: &mut [u32], by: GroupBy, today: NaiveDate, tags: &[u64]) -> Vec<GroupHead> {
    let starts = date_starts(today);
    let ranks = if by == GroupBy::Type { l.extensions().ranks() } else { Vec::new() };
    // The rank of the group of item `i` (smaller first) and its label.
    let key = |i: u32| -> (u32, GroupLabel) {
        let it = l.item(i as usize);
        match by {
            GroupBy::None => (0, GroupLabel::Text("")),
            GroupBy::Type if it.is_dir() => (0, GroupLabel::Text(tr_mark!("list.folder"))),
            GroupBy::Type => (1 + u32::from(ranks[it.ext_id as usize]), GroupLabel::Extension(it.ext_id)),
            GroupBy::Modified | GroupBy::Created | GroupBy::Accessed | GroupBy::Changed => {
                let time = match by {
                    GroupBy::Created => it.created,
                    GroupBy::Accessed => l.accessed(i as usize),
                    GroupBy::Changed => l.changed(i as usize),
                    _ => it.modified,
                };
                let g = starts.iter().position(|&s| time >= s).unwrap_or(7);
                (g as u32, GroupLabel::Text(DATE_GROUPS[g]))
            }
            GroupBy::Size if it.is_dir() => (SIZE_GROUPS.len() as u32, GroupLabel::Text(tr_mark!("common.folders"))),
            GroupBy::Tags => match tags.get(i as usize).copied().unwrap_or(0) {
                0 => (u64::BITS, GroupLabel::Text(tr_mark!("list.no_tags"))),
                mask => (mask.trailing_zeros(), GroupLabel::Tag(mask.trailing_zeros() as u8)),
            },
            GroupBy::Duplicates => match tags.get(i as usize).copied().unwrap_or(0) {
                0 => (u32::MAX - 1, GroupLabel::Text(tr_mark!("compare.unique_files"))),
                g => (g as u32 - 1, GroupLabel::Duplicate(g as u32 - 1)),
            },
            GroupBy::Size => {
                let g = SIZE_GROUPS.iter().position(|&(max, _)| it.size <= max).unwrap_or(SIZE_GROUPS.len() - 1);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listing::{ATTR_DIRECTORY, ItemMeta};

    fn sample() -> Listing {
        let mut l = Listing::default();
        l.push_str("b.txt", ItemMeta { size: 20 << 10, ..Default::default() });
        l.push_str("dir", ItemMeta { attrs: ATTR_DIRECTORY, ..Default::default() });
        l.push_str("a.jpg", ItemMeta { size: 0, ..Default::default() });
        l.push_str("c.txt", ItemMeta { size: 1, ..Default::default() });
        l
    }

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 8).unwrap()
    }

    #[test]
    fn type_groups_put_folders_first_and_keep_the_order_inside() {
        let l = sample();
        let mut view = vec![0, 1, 2, 3];
        let heads = group(&l, &mut view, GroupBy::Type, today());
        assert_eq!((view, heads.len()), (vec![1, 2, 0, 3], 3));
    }

    #[test]
    fn size_groups_follow_explorer() {
        let l = sample();
        let mut view = vec![0, 1, 2, 3];
        let heads = group(&l, &mut view, GroupBy::Size, today());
        let labels: Vec<GroupLabel> = heads.iter().map(|h| h.label).collect();
        assert_eq!(
            labels,
            [
                GroupLabel::Text(tr_mark!("list.empty")),
                GroupLabel::Text(tr_mark!("list.size_tiny")),
                GroupLabel::Text(tr_mark!("list.size_small")),
                GroupLabel::Text(tr_mark!("common.folders"))
            ]
        );
    }

    #[test]
    fn old_items_are_a_long_time_ago() {
        let l = sample();
        let mut view = vec![0];
        let heads = group(&l, &mut view, GroupBy::Modified, today());
        assert_eq!(heads[0].label, GroupLabel::Text(tr_mark!("list.long_time_ago")));
    }

    #[test]
    fn tag_groups_go_by_the_first_tag_with_untagged_items_last() {
        let l = sample();
        let mut view = vec![0, 1, 2, 3];
        let heads = group_tagged(&l, &mut view, GroupBy::Tags, today(), &[0, 0b100, 0b110, 0b1]);
        assert_eq!(view, [3, 2, 1, 0]);
        let labels: Vec<GroupLabel> = heads.iter().map(|h| h.label).collect();
        assert_eq!(
            labels,
            [GroupLabel::Tag(0), GroupLabel::Tag(1), GroupLabel::Tag(2), GroupLabel::Text("list.no_tags")]
        );
    }

    #[test]
    fn duplicate_groups_come_in_their_order_with_unique_files_last() {
        let l = sample();
        let mut view = vec![0, 1, 2, 3];
        let heads = group_tagged(&l, &mut view, GroupBy::Duplicates, today(), &[0, 2, 1, 2]);
        assert_eq!(view, [2, 1, 3, 0]);
        let labels: Vec<GroupLabel> = heads.iter().map(|h| h.label).collect();
        assert_eq!(
            labels,
            [GroupLabel::Duplicate(0), GroupLabel::Duplicate(1), GroupLabel::Text("compare.unique_files")]
        );
    }

    #[test]
    fn heads_count_their_rows() {
        let l = sample();
        let mut view = vec![0, 1, 2, 3];
        let heads = group(&l, &mut view, GroupBy::Type, today());
        assert_eq!(heads.iter().map(|h| h.rows).sum::<u32>(), 4);
    }
}
