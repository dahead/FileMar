//! "Group by" of the details view (Explorer): the shown items are reordered so each group stands together (a
//! stable reorder, so the sort order holds inside a group), and the groups' first rows are returned for the
//! headers.

use super::group_ranges::{DateGroup, DateGroups, SizeGroup};
use super::sort::FolderPlacement;
use super::{ExtId, ExtTable, ItemIx, ItemVec, Listing};
use crate::tags::TagSet;
use chrono::NaiveDate;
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
    /// A message id.
    Text(&'static str),
    Size(SizeGroup),
    Date(DateGroup),
    /// The extension of the group's files (`None`: files without one).
    Extension(Option<ExtId>),
    /// The tag at this position of the tag list.
    Tag(u8),
    /// The duplicate group with this index of a compare result.
    Duplicate(u32),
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
    let dates = DateGroups::new(today);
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
                let g = dates.of(time);
                (g as u32, GroupLabel::Date(g))
            }
            GroupBy::Size if it.is_dir() => (SizeGroup::ALL.len() as u32, GroupLabel::Text(tr_mark!("common.folders"))),
            GroupBy::Tags => match TagSet::from_bits(tags.get(i).copied().unwrap_or(0)).first() {
                None => (u64::BITS, GroupLabel::Text(tr_mark!("list.no_tags"))),
                Some(pos) => (pos.into(), GroupLabel::Tag(pos)),
            },
            GroupBy::Duplicates => match tags.get(i).copied().unwrap_or(0) {
                0 => (u32::MAX - 1, GroupLabel::Text(tr_mark!("compare.unique_files"))),
                g => (g as u32 - 1, GroupLabel::Duplicate(g as u32 - 1)),
            },
            GroupBy::Size => {
                let g = SizeGroup::of(it.size);
                (g as u32, GroupLabel::Size(g))
            }
        }
    };
    if by == GroupBy::None || view.is_empty() {
        return Vec::new();
    }
    view.sort_by_cached_key(|&i| key(i).0);
    let mut heads: Vec<GroupHead> = Vec::new();
    let mut current: Option<u32> = None;
    for (row, &i) in view.iter().enumerate() {
        let (rank, label) = key(i);
        if current != Some(rank) {
            current = Some(rank);
            heads.push(GroupHead { first_row: row as u32, rows: 0, label });
        }
        if let Some(head) = heads.last_mut() {
            head.rows += 1;
        }
    }
    heads
}
