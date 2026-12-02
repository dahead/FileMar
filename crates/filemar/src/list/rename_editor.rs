//! The state of the inline rename: the renamed item with its name when the rename began, the text field (made on the
//! next render, which has the window) with the reason the text is no valid name, and a rename asked to start once
//! the reselected items are shown (a new folder or file).

use crate::list::Lifecycle;
use crate::widgets::TextInput;
use filemar_fs::listing::{ItemIx, Listing, row_of};
use gpui::{Entity, Subscription};

struct Edit {
    item: ItemIx,
    original: String,
    /// Created on the next render (it needs the window); until then only the request exists.
    input: Option<(Entity<TextInput>, Subscription)>,
    /// Why the current text is not a valid name.
    problem: Option<&'static str>,
    /// The field got the keyboard (a blur before that is not the user leaving it).
    focused: bool,
}

/// The inline rename of one list.
#[derive(Default)]
pub(super) struct RenameEditor {
    edit: Option<Edit>,
    /// Start renaming the reselected item.
    after_reselect: bool,
}

impl RenameEditor {
    /// A rename is open.
    pub(super) fn is_open(&self) -> bool {
        self.edit.is_some()
    }

    /// The items may not be unloaded: the field names an item.
    pub(super) fn pins_items(&self) -> bool {
        self.is_open()
    }

    /// What the window's bars read of it.
    pub(super) fn stamp(&self, h: &mut impl std::hash::Hasher) {
        std::hash::Hash::hash(&self.is_open(), h);
    }

    /// Opens a rename of `item`, named `original` now.
    pub(super) fn begin(&mut self, item: ItemIx, original: String) {
        self.edit = Some(Edit { item, original, input: None, problem: None, focused: false });
    }

    /// Ends the rename without renaming.
    pub(super) fn end(&mut self) {
        self.edit = None;
    }

    /// The renamed item is not shown any more.
    pub(super) fn on_lifecycle(&mut self, ev: Lifecycle) {
        match ev {
            Lifecycle::FolderLeft | Lifecycle::ItemsCleared(_) => self.end(),
            // The memory budget skips a list with a rename open.
            Lifecycle::Unloaded => {}
        }
    }

    /// Ends the rename: its item and its name when it began.
    pub(super) fn take(&mut self) -> Option<(ItemIx, String)> {
        self.edit.take().map(|e| (e.item, e.original))
    }

    /// The renamed item.
    pub(super) fn item(&self) -> Option<ItemIx> {
        self.edit.as_ref().map(|e| e.item)
    }

    /// The renamed item and its name, while the field is still to be made.
    pub(super) fn wants_input(&self) -> Option<(ItemIx, &str)> {
        self.edit.as_ref().filter(|e| e.input.is_none()).map(|e| (e.item, e.original.as_str()))
    }

    pub(super) fn set_input(&mut self, input: Entity<TextInput>, sub: Subscription) {
        if let Some(e) = &mut self.edit {
            e.input = Some((input, sub));
        }
    }

    /// The text field, once made.
    pub(super) fn input(&self) -> Option<&Entity<TextInput>> {
        self.edit.as_ref()?.input.as_ref().map(|(input, _)| input)
    }

    /// Why the text is not a valid name.
    pub(super) fn problem(&self) -> Option<&'static str> {
        self.edit.as_ref()?.problem
    }

    pub(super) fn set_problem(&mut self, problem: Option<&'static str>) {
        if let Some(e) = &mut self.edit {
            e.problem = problem;
        }
    }

    /// The field has had the keyboard.
    pub(super) fn focused(&self) -> bool {
        self.edit.as_ref().is_some_and(|e| e.focused)
    }

    pub(super) fn set_focused(&mut self) {
        if let Some(e) = &mut self.edit {
            e.focused = true;
        }
    }

    /// A reload replaced the listing (other item numbers): the rename follows its item by name; a renamed item that
    /// is gone ends it.
    pub(super) fn follow(&mut self, listing: &Listing) {
        let find = |name: &str| listing.ixs().find(|&i| listing.name(i) == name && !listing[i].is_removed());
        if let Some(e) = &mut self.edit {
            match find(&e.original) {
                Some(item) => e.item = item,
                None => self.edit = None,
            }
        }
    }

    /// Ends a rename whose item is not in the shown order `view` (filtered out, deleted).
    pub(super) fn drop_if_lost(&mut self, view: &[ItemIx]) {
        if self.edit.as_ref().is_some_and(|e| row_of(view, e.item).is_none()) {
            self.edit = None;
        }
    }

    /// Asks for a rename of the item reselected next.
    pub(super) fn begin_after_reselect(&mut self) {
        self.after_reselect = true;
    }

    /// Whether a rename was asked for the reselected item; the request goes.
    pub(super) fn take_after_reselect(&mut self) -> bool {
        std::mem::take(&mut self.after_reselect)
    }
}

#[cfg(test)]
mod tests {
    use super::RenameEditor;
    use crate::list::{Cleared, Lifecycle};
    use filemar_fs::listing::ItemIx;

    #[test]
    fn leaving_the_folder_ends_the_rename() {
        let mut r = RenameEditor::default();
        r.begin(ItemIx::new(3), "a.txt".into());
        r.on_lifecycle(Lifecycle::FolderLeft);
        assert!(!r.is_open());
    }

    #[test]
    fn clearing_the_items_ends_the_rename_unloading_does_not() {
        let mut r = RenameEditor::default();
        r.begin(ItemIx::new(0), "b".into());
        r.on_lifecycle(Lifecycle::Unloaded);
        assert!(r.is_open());
        r.on_lifecycle(Lifecycle::ItemsCleared(Cleared::Search));
        assert!(!r.is_open());
    }
}
