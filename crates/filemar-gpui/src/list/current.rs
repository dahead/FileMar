//! The item previews follow (preview pane, quick look). Port glue of the preview stage: when the list's own port
//! brings `current_item` (egui `list/actions.rs`), this file goes.

use super::FileList;
use std::path::PathBuf;

impl FileList {
    /// The focused item if it is selected, else the first selected one: (path, is folder).
    pub fn current_item(&self) -> Option<(PathBuf, bool)> {
        let item =
            self.sel.cursor.filter(|&c| self.sel.is_selected(c)).or_else(|| self.sel.in_order(&self.view).next())?;
        Some((self.listing.path(&self.folder, item as usize), self.listing.item(item as usize).is_dir()))
    }

    pub fn has_selection(&self) -> bool {
        self.sel.count() > 0
    }
}
