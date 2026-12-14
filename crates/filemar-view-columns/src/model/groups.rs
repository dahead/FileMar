//! The groups of "Group by" in a side column: what it groups by ([`SideGrouping`]), the groups the user collapsed
//! there ([`CollapsedGroups`]) and what the column shows of its listing ([`SideRows`]).

use super::SideListing;
use filemar_fs::listing::{self, GroupBy, GroupHead, GroupLabel, ItemIx};
use filemar_view::layout::{GroupIx, GroupStarts};

/// What a side column groups its items by: "Group by" of the list where the folder's own items tell it (their type,
/// a date, their size). Tags and duplicate groups are read for the list's own items only, so they leave a side
/// column ungrouped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SideGrouping(GroupBy);

impl SideGrouping {
    pub(crate) fn of(by: GroupBy) -> SideGrouping {
        SideGrouping(match by {
            GroupBy::Tags | GroupBy::Duplicates => GroupBy::None,
            GroupBy::None
            | GroupBy::Type
            | GroupBy::Modified
            | GroupBy::Size
            | GroupBy::Created
            | GroupBy::Accessed
            | GroupBy::Changed => by,
        })
    }

    pub(crate) fn by(self) -> GroupBy {
        self.0
    }
}

/// The groups the user collapsed in one column, by their labels; they last as long as the column shows its folder.
#[derive(Default)]
pub(crate) struct CollapsedGroups(Vec<GroupLabel>);

impl CollapsedGroups {
    fn contains(&self, label: GroupLabel) -> bool {
        self.0.contains(&label)
    }

    /// Collapses the group labelled `label`, or shows it again.
    pub(crate) fn toggle(&mut self, label: GroupLabel) {
        match self.0.iter().position(|&l| l == label) {
            Some(at) => _ = self.0.swap_remove(at),
            None => self.0.push(label),
        }
    }
}

/// What a side column shows of its listing: the items without those of its collapsed groups, the groups' heads
/// (each with its whole item count) and where each group starts among the items.
#[derive(Default)]
pub(crate) struct SideRows {
    items: Vec<ItemIx>,
    heads: Vec<GroupHead>,
    starts: GroupStarts,
}

impl SideRows {
    /// The rows of `side` without the items of the groups in `collapsed`.
    pub(crate) fn of(side: &SideListing, collapsed: &CollapsedGroups) -> SideRows {
        let (mut items, mut heads) = (side.shown().to_vec(), side.heads().to_vec());
        listing::collapse(&mut items, &mut heads, |label| collapsed.contains(label));
        let starts = GroupStarts::new(heads.iter().map(|g| g.first_row));
        SideRows { items, heads, starts }
    }

    /// The shown items in order.
    pub(crate) fn items(&self) -> &[ItemIx] {
        &self.items
    }

    /// The groups' heads in order (none: not grouped).
    pub(crate) fn heads(&self) -> &[GroupHead] {
        &self.heads
    }

    /// Where each group starts among the items.
    pub(crate) fn starts(&self) -> &GroupStarts {
        &self.starts
    }

    /// The label of group `group`.
    pub(crate) fn label(&self, group: GroupIx) -> Option<GroupLabel> {
        self.heads.get(group.as_usize()).map(|g| g.label)
    }
}
