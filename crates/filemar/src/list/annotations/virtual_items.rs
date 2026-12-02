//! What the list knows about the items of the virtual places, read with them: the trash's entries (id, original
//! place, real path) and the real paths of a tag view's or a compare view's items, which lie in many folders.

use filemar_fs::listing::{ItemIx, ItemVec};
use filemar_fs::path::{LocalPath, PlaceKind};
use filemar_platform::TrashEntry;
use filemar_view::core::ListCore;

/// The items' facts of the trash and of the views over many folders, by item index (from their last read).
pub(in crate::list) struct VirtualItems {
    /// In the trash: each item's id, original place and real path.
    trash: ItemVec<TrashEntry>,
    /// In a tag view or a compare view: each item's real path.
    paths: ItemVec<LocalPath>,
}

impl VirtualItems {
    pub(in crate::list) fn new() -> Self {
        VirtualItems { trash: ItemVec::new(), paths: ItemVec::new() }
    }

    /// The trash's read listed its entries.
    pub(in crate::list) fn set_trash(&mut self, entries: ItemVec<TrashEntry>) {
        self.trash = entries;
    }

    /// A tag view's or a compare view's read listed its items' real paths (or a cached folder brought them back).
    pub(in crate::list) fn set_paths(&mut self, paths: ItemVec<LocalPath>) {
        self.paths = paths;
    }

    /// The real paths go with the folder (into its cache, or away).
    pub(in crate::list) fn take_paths(&mut self) -> ItemVec<LocalPath> {
        std::mem::replace(&mut self.paths, ItemVec::new())
    }

    /// How many items have a real path.
    pub(in crate::list) fn path_count(&self) -> usize {
        self.paths.len()
    }

    /// The trash entry of item `i` (only while the trash is shown).
    pub(in crate::list) fn trash_entry(&self, core: &ListCore, i: ItemIx) -> Option<&TrashEntry> {
        if self.trash.is_empty() || !core.place().kind().is_trash() { None } else { self.trash.get(i) }
    }

    /// The real path of item `i` of a tag view or a compare view.
    pub(in crate::list) fn tagged_path(&self, core: &ListCore, i: ItemIx) -> Option<&LocalPath> {
        let many_folders = *core.place().kind() == PlaceKind::Tag || core.place().kind().compare_job().is_some();
        if self.paths.is_empty() || !many_folders { None } else { self.paths.get(i) }
    }
}
