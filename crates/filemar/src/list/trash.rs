//! The list showing the recycle bin / trash (`::Trash`): which items are selected there (restoring and deleting
//! them are operations' tasks; the list reads the trash again when one ends).

use super::FileList;
use filemar_fs::listing::ItemIx;
use filemar_platform::TrashEntry;
use std::ffi::OsString;
use std::path::PathBuf;

impl FileList {
    /// The list shows the trash.
    pub(crate) fn in_trash(&self) -> bool {
        self.core.place().kind().is_trash()
    }

    /// The trash entry of item `i` (only while the trash is shown).
    pub(super) fn trash_entry(&self, i: ItemIx) -> Option<&TrashEntry> {
        self.info().trash_entry(&self.core, i)
    }

    /// The ids of the selected trash items.
    pub(crate) fn selected_trash_ids(&self) -> Vec<OsString> {
        self.core
            .sel()
            .in_order(self.core.shown().view())
            .filter_map(|i| self.trash_entry(i))
            .map(|e| e.id.clone())
            .collect()
    }

    /// The original paths of the selected trash items (what the card of deleting them names).
    pub(crate) fn selected_trash_originals(&self) -> Vec<PathBuf> {
        self.core
            .sel()
            .in_order(self.core.shown().view())
            .filter_map(|i| self.trash_entry(i))
            .map(|e| e.original.clone())
            .collect()
    }
}
