//! Which items are shown and in which order: all items sorted (`order`), and of them the shown ones (hidden items,
//! duplicate entries and filtered items removed; grouped in details with "Group by"), with the sort, the folders'
//! placement and the switches for hidden items and duplicate entries they were made with. The version tells whatever was built from the shown items (a view's table) to build
//! again. Read-only outside the core: it changes through the core's operations (`core::items`).

use filemar_core::settings::SortOrder;
use filemar_fs::listing::{DuplicateEntries, FolderPlacement, Hidden, ItemIx, Visibility};

pub struct Shown {
    /// The shown items in order: changed only through [`Self::set_view`] and its siblings, which bump the version.
    pub(super) view: Vec<ItemIx>,
    /// All items, sorted (the shown items are made from it).
    pub(super) order: Vec<ItemIx>,
    pub(super) sort: SortOrder,
    /// Folders before or after the files (the setting, the same for every list).
    pub(super) folders: FolderPlacement,
    pub(super) show_hidden: bool,
    /// Whether the entries a folder lists a second time are shown.
    pub(super) duplicates: DuplicateEntries,
    /// Bumped whenever the shown items change (sorting, filtering, new items).
    version: u64,
}

impl Shown {
    pub fn new(sort: SortOrder, visibility: Visibility, folders: FolderPlacement) -> Self {
        let (show_hidden, duplicates) = (visibility.hidden == Hidden::Show, visibility.duplicates);
        Self { view: Vec::new(), order: Vec::new(), sort, folders, show_hidden, duplicates, version: 0 }
    }

    /// The shown items in order.
    pub fn view(&self) -> &[ItemIx] {
        &self.view
    }

    /// Shows `view`: bumps the version, so what was built from the shown items is built again.
    pub(super) fn set_view(&mut self, view: Vec<ItemIx>) {
        self.version += 1;
        self.view = view;
    }

    /// Takes the shown items out (their storage to build them again in), showing none.
    pub(super) fn take_view(&mut self) -> Vec<ItemIx> {
        self.version += 1;
        std::mem::take(&mut self.view)
    }

    /// Shows nothing, keeping the storage.
    pub(super) fn clear_view(&mut self) {
        self.version += 1;
        self.view.clear();
    }

    /// Bumped whenever the shown items change.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// All items, sorted.
    pub fn order(&self) -> &[ItemIx] {
        &self.order
    }

    /// How many indices both orders hold room for (the memory budget).
    pub fn capacity(&self) -> usize {
        self.view.capacity() + self.order.capacity()
    }

    pub fn sort(&self) -> SortOrder {
        self.sort
    }

    pub fn folders(&self) -> FolderPlacement {
        self.folders
    }

    pub fn show_hidden(&self) -> bool {
        self.show_hidden
    }

    pub fn duplicates(&self) -> DuplicateEntries {
        self.duplicates
    }

    /// Which of the items are shown before any filter: by the switches for hidden items and duplicate entries.
    pub fn visibility(&self) -> Visibility {
        Visibility { hidden: Hidden::from_show_hidden(self.show_hidden), duplicates: self.duplicates }
    }
}
