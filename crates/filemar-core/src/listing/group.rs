//! "Group by" of the details view (Explorer): the shown items are reordered so each group stands together (a
//! stable reorder, so the sort order holds inside a group), and the groups' first rows are returned for the
//! headers. Date groups follow Explorer's wording (Today, Yesterday, Earlier this week, …), size groups its
//! thresholds (Tiny up to 16 KB, Small up to 1 MB, …).

use super::Listing;
use crate::tr_mark;
use chrono::{Datelike, Local, NaiveDate, TimeZone};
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
    /// A label the caller of [`group_with`] keeps (plugins' groups), by its number.
    Custom(u32),
}

/// Date group names, newest first.
const DATE_GROUPS: [&str; 8] = [
    tr_mark!("Today"),
    tr_mark!("Yesterday"),
    tr_mark!("Earlier this week"),
    tr_mark!("Last week"),
    tr_mark!("Earlier this month"),
    tr_mark!("Last month"),
    tr_mark!("Earlier this year"),
    tr_mark!("A long time ago"),
];

/// Size groups (upper bound inclusive, name), smallest first; folders come last.
const SIZE_GROUPS: [(u64, &str); 7] = [
    (0, tr_mark!("Empty")),
    (16 << 10, tr_mark!("Tiny (0 – 16 KB)")),
    (1 << 20, tr_mark!("Small (16 KB – 1 MB)")),
    (128 << 20, tr_mark!("Medium (1 – 128 MB)")),
    (1 << 30, tr_mark!("Large (128 MB – 1 GB)")),
    (4 << 30, tr_mark!("Huge (1 – 4 GB)")),
    (u64::MAX, tr_mark!("Gigantic (> 4 GB)")),
];

/// Start (Unix seconds, local time) of each date group but "A long time ago", newest first.
fn date_starts(today: NaiveDate) -> [i64; 7] {
    let midnight = |d: NaiveDate| {
        d.and_hms_opt(0, 0, 0)
            .and_then(|t| Local.from_local_datetime(&t).earliest())
            .map_or(i64::MIN, |t| t.timestamp())
    };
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
    let starts = date_starts(today);
    let ranks = if by == GroupBy::Type { l.extensions().ranks() } else { Vec::new() };
    // The rank of the group of item `i` (smaller first) and its label.
    let key = |i: u32| -> (u32, GroupLabel) {
        let it = l.item(i as usize);
        match by {
            GroupBy::None => (0, GroupLabel::Text("")),
            GroupBy::Type if it.is_dir() => (0, GroupLabel::Text(tr_mark!("Folder"))),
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
            GroupBy::Size if it.is_dir() => (SIZE_GROUPS.len() as u32, GroupLabel::Text(tr_mark!("Folders"))),
            GroupBy::Size => {
                let g = SIZE_GROUPS.iter().position(|&(max, _)| it.size <= max).unwrap_or(SIZE_GROUPS.len() - 1);
                (g as u32, GroupLabel::Text(SIZE_GROUPS[g].1))
            }
        }
    };
    if by == GroupBy::None {
        return Vec::new();
    }
    group_with(view, key)
}

/// Reorders `view` into the groups `key` names for each item (its rank – smaller first – and label; stable, so the
/// order inside a group holds) and returns the groups in display order.
pub fn group_with(view: &mut [u32], key: impl Fn(u32) -> (u32, GroupLabel)) -> Vec<GroupHead> {
    if view.is_empty() {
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
                GroupLabel::Text(tr_mark!("Empty")),
                GroupLabel::Text(tr_mark!("Tiny (0 – 16 KB)")),
                GroupLabel::Text(tr_mark!("Small (16 KB – 1 MB)")),
                GroupLabel::Text(tr_mark!("Folders"))
            ]
        );
    }

    #[test]
    fn old_items_are_a_long_time_ago() {
        let l = sample();
        let mut view = vec![0];
        let heads = group(&l, &mut view, GroupBy::Modified, today());
        assert_eq!(heads[0].label, GroupLabel::Text("A long time ago"));
    }

    #[test]
    fn heads_count_their_rows() {
        let l = sample();
        let mut view = vec![0, 1, 2, 3];
        let heads = group(&l, &mut view, GroupBy::Type, today());
        assert_eq!(heads.iter().map(|h| h.rows).sum::<u32>(), 4);
    }
}
