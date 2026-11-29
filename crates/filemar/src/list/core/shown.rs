//! Which items are shown and in which order: all items sorted (`order`), and of them the shown ones (hidden and
//! filtered items removed; grouped in details with "Group by"), with the sort, the folders' placement and the hidden
//! switch they were made with. The version tells whatever was built from the shown items (a view's table) to build again.

use filemar_fs::listing::{FolderPlacement, ItemIx, SortOrder};

pub(in crate::list) struct Shown {
    /// The shown items in order: changed only through [`Self::view_mut`], which bumps the version.
    view: Vec<ItemIx>,
    /// All items, sorted (the shown items are made from it).
    order: Vec<ItemIx>,
    sort: SortOrder,
    /// Folders before or after the files (the setting, the same for every list).
    folders: FolderPlacement,
    show_hidden: bool,
    /// Bumped whenever the shown items change (sorting, filtering, new items).
    version: u64,
}

impl Shown {
    pub(in crate::list) fn new(sort: SortOrder, show_hidden: bool, folders: FolderPlacement) -> Self {
        Self { view: Vec::new(), order: Vec::new(), sort, folders, show_hidden, version: 0 }
    }

    /// The shown items in order.
    pub(in crate::list) fn view(&self) -> &[ItemIx] {
        &self.view
    }

    /// The shown items for a change: bumps the version, so what was built from them is built again.
    pub(in crate::list) fn view_mut(&mut self) -> &mut Vec<ItemIx> {
        self.version += 1;
        &mut self.view
    }

    /// Bumped whenever the shown items change.
    pub(in crate::list) fn version(&self) -> u64 {
        self.version
    }

    /// All items, sorted.
    pub(in crate::list) fn order(&self) -> &[ItemIx] {
        &self.order
    }

    /// All items' order for a change (sorting, new or gone items); the shown items are made from it afterwards.
    pub(in crate::list) fn order_mut(&mut self) -> &mut Vec<ItemIx> {
        &mut self.order
    }

    /// How many indices both orders hold room for (the memory budget).
    pub(in crate::list) fn capacity(&self) -> usize {
        self.view.capacity() + self.order.capacity()
    }

    pub(in crate::list) fn sort(&self) -> SortOrder {
        self.sort
    }

    pub(in crate::list) fn set_sort(&mut self, sort: SortOrder) {
        self.sort = sort;
    }

    pub(in crate::list) fn folders(&self) -> FolderPlacement {
        self.folders
    }

    /// Sets the folders' placement; the items are sorted again by the caller.
    pub(in crate::list) fn set_folders(&mut self, folders: FolderPlacement) {
        self.folders = folders;
    }

    pub(in crate::list) fn show_hidden(&self) -> bool {
        self.show_hidden
    }

    pub(in crate::list) fn set_show_hidden(&mut self, on: bool) {
        self.show_hidden = on;
    }
}
