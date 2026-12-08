//! The files a view carries from one folder to another: references to them (nothing is copied while they are
//! carried), picked up from the shown folder and dropped elsewhere as an undoable copy or move.

use crate::view_cx::{ViewEvent, ViewMut};
use filemar_fs::listing::ItemIx;
use filemar_fs::path::{ItemAccess, ItemLocation, Place};
use filemar_fs::transfer::TransferMode;

/// The carried files, and what may be done with them: files from a folder they cannot be taken away from (an
/// archive) are only copied.
pub struct Carried {
    files: Vec<ItemLocation>,
    access: ItemAccess,
}

impl Default for Carried {
    fn default() -> Self {
        Self { files: Vec::new(), access: ItemAccess::Removable }
    }
}

impl Carried {
    pub fn files(&self) -> &[ItemLocation] {
        &self.files
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// Whether every carried file can be taken away from where it lies.
    pub fn access(&self) -> ItemAccess {
        self.access
    }

    /// Picks `items` of the shown folder up; returns how many were not carried yet.
    pub fn take(&mut self, vcx: &ViewMut<'_>, items: impl IntoIterator<Item = ItemIx>) -> usize {
        let mut taken = 0;
        for file in items.into_iter().filter_map(|item| vcx.item_location(item)) {
            if !self.files.contains(&file) {
                self.files.push(file);
                taken += 1;
            }
        }
        if !vcx.core.place_is(Place::items_removable) {
            self.access = ItemAccess::ReadOnly;
        }
        taken
    }

    /// Drops every carried file into `target` by `mode`; returns how many there were.
    pub fn drop_into(&mut self, vcx: &mut ViewMut<'_>, mode: TransferMode, target: Place) -> usize {
        let Carried { files: sources, access } = std::mem::take(self);
        let count = sources.len();
        vcx.emit(ViewEvent::Transfer { mode, sources, access, target });
        count
    }

    /// Stops carrying the files `gone` holds for (nothing happens to them).
    pub fn let_go_of(&mut self, gone: impl Fn(&ItemLocation) -> bool) {
        self.files.retain(|f| !gone(f));
        if self.files.is_empty() {
            self.access = ItemAccess::Removable;
        }
    }

    /// Stops carrying every file (nothing happens to them).
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}
