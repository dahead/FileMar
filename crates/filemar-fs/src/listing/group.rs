//! "Group by" of the details view (Explorer): the shown items are reordered so each group stands together (a
//! stable reorder, so the sort order holds inside a group), and the groups' first rows are returned for the
//! headers. A collapsed group keeps its header and shows none of its items ([`collapse`]).

use super::group_ranges::{DateGroup, DateGroups, SizeGroup};
use super::sort::FolderPlacement;
use super::{ExtId, ExtTable, ItemIx, ItemVec, Listing, Row};
use crate::tags::{TagBit, TagSet};
use chrono::NaiveDate;
use filemar_i18n::{Choice, tr_mark};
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

impl GroupBy {
    /// The grouping's name (message id), in the settings and the Group by menu.
    pub const fn label(self) -> &'static str {
        match self {
            GroupBy::None => tr_mark!("cmd.none"),
            GroupBy::Type => tr_mark!("common.type"),
            GroupBy::Modified => tr_mark!("common.date_modified"),
            GroupBy::Size => tr_mark!("common.size"),
            GroupBy::Created => tr_mark!("common.date_created"),
            GroupBy::Accessed => tr_mark!("common.date_accessed"),
            GroupBy::Changed => tr_mark!("common.date_changed"),
            GroupBy::Tags => tr_mark!("common.tags"),
            GroupBy::Duplicates => tr_mark!("list.group_duplicates"),
        }
    }
}

/// Grouping by duplicates belongs to the compare result's view and is not offered with the others.
impl Choice for GroupBy {
    const ALL: &'static [GroupBy] = &[
        GroupBy::None,
        GroupBy::Type,
        GroupBy::Modified,
        GroupBy::Created,
        GroupBy::Accessed,
        GroupBy::Changed,
        GroupBy::Size,
        GroupBy::Tags,
    ];

    fn label(self) -> &'static str {
        GroupBy::label(self)
    }
}

/// One group of the view: where its rows start, how many items it has and what its header says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupHead {
    /// The row its shown items start at (a collapsed group shows none: the next group starts there too).
    pub first_row: Row,
    /// How many items the group has, shown or not.
    pub rows: u32,
    /// What the header says; it also tells the groups of one grouping apart, however the items are sorted.
    pub label: GroupLabel,
}

/// A group header's text: fixed (translated by the UI) or an extension ("TXT File", named by the UI).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GroupLabel {
    /// A message id.
    Text(&'static str),
    Size(SizeGroup),
    Date(DateGroup),
    /// The extension of the group's files (`None`: files without one).
    Extension(Option<ExtId>),
    /// The tag with this bit of the tag list.
    Tag(TagBit),
    Duplicate(DuplicateGroup),
}

/// A duplicate group of a compare result (`crate::compare`), by its index among the result's groups.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DuplicateGroup(u32);

impl DuplicateGroup {
    pub fn new(index: usize) -> Self {
        DuplicateGroup(index as u32)
    }

    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// What grouping reads per item index beside the listing, for the groupings that need it.
#[derive(Clone, Copy)]
pub enum GroupMarks<'a> {
    None,
    /// The tags of each item, for [`GroupBy::Tags`].
    Tags(&'a ItemVec<TagSet>),
    /// The duplicate group of each compared file, for [`GroupBy::Duplicates`].
    Duplicates(&'a ItemVec<Option<DuplicateGroup>>),
}

impl GroupMarks<'_> {
    /// The tags of item `i` (none without tag marks).
    fn tags(self, i: ItemIx) -> TagSet {
        match self {
            GroupMarks::Tags(sets) => sets.get(i).copied().unwrap_or_default(),
            GroupMarks::None | GroupMarks::Duplicates(_) => TagSet::EMPTY,
        }
    }

    /// The duplicate group of item `i`.
    fn duplicate(self, i: ItemIx) -> Option<DuplicateGroup> {
        match self {
            GroupMarks::Duplicates(groups) => groups.get(i).copied().flatten(),
            GroupMarks::None | GroupMarks::Tags(_) => None,
        }
    }
}

/// Reorders `view` (item indices of `l`) into groups (stable) and returns the groups in display order, nothing for
/// [`GroupBy::None`]; `marks` hold the tags or duplicate groups for grouping by them (missing ones count as none).
/// Grouped by type, the folders' group comes
/// first or last as `folders` says, and `types` holds the group of each extension: extensions with the same type
/// name ("jpg", "jpeg") share one group, the groups ordered by type name. Without a table that fits the extensions
/// of `l` each extension is a group of its own, in alphabetical order.
pub fn group_tagged(
    l: &Listing,
    view: &mut [ItemIx],
    by: GroupBy,
    folders: FolderPlacement,
    today: NaiveDate,
    marks: GroupMarks<'_>,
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
            GroupBy::Tags => match marks.tags(i).first() {
                None => (TagBit::COUNT as u32, GroupLabel::Text(tr_mark!("list.no_tags"))),
                Some(bit) => (bit.position() as u32, GroupLabel::Tag(bit)),
            },
            GroupBy::Duplicates => match marks.duplicate(i) {
                None => (u32::MAX - 1, GroupLabel::Text(tr_mark!("compare.unique_files"))),
                Some(g) => (g.0, GroupLabel::Duplicate(g)),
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
            heads.push(GroupHead { first_row: Row::new(row), rows: 0, label });
        }
        if let Some(head) = heads.last_mut() {
            head.rows += 1;
            // Extensions that share a type name share a group: it is labelled by the same one in every sort order.
            if let (GroupLabel::Extension(mine), GroupLabel::Extension(other)) = (&mut head.label, label) {
                *mine = (*mine).min(other);
            }
        }
    }
    heads
}

/// Takes the items of the groups `collapsed` names out of `view` (grouped into `heads`): such a group keeps its
/// place and its item count and shows no rows, and the groups after it start that much earlier. Without heads the
/// view is not grouped and stays as it is.
pub fn collapse(view: &mut Vec<ItemIx>, heads: &mut [GroupHead], collapsed: impl Fn(GroupLabel) -> bool) {
    if heads.is_empty() {
        return;
    }
    let mut shown = 0;
    for head in heads {
        let (start, len) = (head.first_row.as_usize(), head.rows as usize);
        head.first_row = Row::new(shown);
        if !collapsed(head.label) {
            view.copy_within(start..start + len, shown);
            shown += len;
        }
    }
    view.truncate(shown);
}
