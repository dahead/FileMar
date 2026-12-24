//! The list showing the recycle bin / trash (`::Trash`): which items are selected there (restoring and deleting
//! them are operations' tasks; the list reads the trash again when one ends).

use super::FileList;
use super::annotations::SourceItem;
use filemar_fs::listing::ItemIx;
use filemar_fs::path::Place;
use filemar_platform::{TrashEntry, TrashId};
use std::path::PathBuf;

impl FileList {
    /// The list shows the trash.
    pub(crate) fn in_trash(&self) -> bool {
        matches!(self.core.place(), Some(Place::Trash))
    }

    /// The trash entry of item `i` (only while the trash is shown).
    pub(super) fn trash_entry(&self, i: ItemIx) -> Option<&TrashEntry> {
        match self.annotations.source().item(i) {
            SourceItem::Trash(entry) => Some(entry),
            SourceItem::InPlace | SourceItem::Drive(_) | SourceItem::Real(_) => None,
        }
    }

    /// The selected trash items.
    pub(crate) fn selected_trash(&self) -> Vec<SelectedTrash> {
        self.core
            .sel()
            .in_order(self.core.shown().view())
            .filter_map(|i| self.trash_entry(i))
            .map(|e| SelectedTrash {
                id: e.id.clone(),
                shown: e.original.clone().unwrap_or_else(|| e.name.clone().into()),
            })
            .collect()
    }
}

/// A selected item of the trash.
pub(crate) struct SelectedTrash {
    pub(crate) id: TrashId,
    /// What the card of deleting it for good names: where it was before it was deleted, else its name.
    pub(crate) shown: PathBuf,
}
