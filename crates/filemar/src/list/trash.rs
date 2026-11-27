//! The list showing the recycle bin / trash (`::Trash`): which items are selected there (restoring and deleting
//! them are operations' tasks; the list reads the trash again when one ends).

use super::FileList;
use filemar_platform::TrashEntry;
use std::ffi::OsString;
use std::path::PathBuf;

impl FileList {
    /// The list shows the trash.
    pub fn in_trash(&self) -> bool {
        filemar_core::virtual_folder::is_trash(&self.core.folder)
    }

    /// The trash entry of item `i` (only while the trash is shown).
    pub(super) fn trash_entry(&self, i: usize) -> Option<&TrashEntry> {
        if self.trash.is_empty() || !self.in_trash() { None } else { self.trash.get(i) }
    }

    /// The ids of the selected trash items.
    pub fn selected_trash_ids(&self) -> Vec<OsString> {
        self.core
            .sel
            .in_order(&self.core.view)
            .filter_map(|i| self.trash_entry(i as usize))
            .map(|e| e.id.clone())
            .collect()
    }

    /// The original paths of the selected trash items (what the card of deleting them names).
    pub fn selected_trash_originals(&self) -> Vec<PathBuf> {
        self.core
            .sel
            .in_order(&self.core.view)
            .filter_map(|i| self.trash_entry(i as usize))
            .map(|e| e.original.clone())
            .collect()
    }
}
