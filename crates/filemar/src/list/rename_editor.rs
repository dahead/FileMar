//! The state of the inline rename: the renamed item with its name when the rename began, the text field (made on the
//! next render, which has the window) with the reason the text is no valid name, and a rename asked to start once
//! the reselected items are shown (a new folder or file).

use crate::list::Lifecycle;
use crate::widgets::{NameField, TextInput};
use filemar_fs::listing::{ItemIx, Listing, row_of};
use filemar_fs::path::Item;
use gpui::{Entity, Subscription};
use std::ffi::{OsStr, OsString};

/// What is renamed.
#[derive(Clone, Debug)]
pub(super) enum Renamed {
    /// One of the list's own items.
    Listed(ItemIx),
    /// The item the shown view picked apart from them.
    Picked(Item),
}

struct Edit {
    subject: Renamed,
    /// The item's name when the rename began.
    name: OsString,
    /// That name as the field's first text.
    original: String,
    /// Created on the next render (it needs the window); until then only the request exists.
    input: Option<(NameField, Subscription)>,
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

    /// Opens a rename of `subject`, named `name` now.
    pub(super) fn begin(&mut self, subject: Renamed, name: OsString) {
        let original = name.to_string_lossy().into_owned();
        self.edit = Some(Edit { subject, name, original, input: None, problem: None, focused: false });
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

    /// Ends the rename: what was renamed and its name when it began.
    pub(super) fn take(&mut self) -> Option<(Renamed, OsString)> {
        self.edit.take().map(|e| (e.subject, e.name))
    }

    /// What is renamed.
    pub(super) fn subject(&self) -> Option<&Renamed> {
        self.edit.as_ref().map(|e| &e.subject)
    }

    /// What is renamed and its name, while the field is still to be made.
    pub(super) fn wants_input(&self) -> Option<(&Renamed, &str)> {
        self.edit.as_ref().filter(|e| e.input.is_none()).map(|e| (&e.subject, e.original.as_str()))
    }

    pub(super) fn set_input(&mut self, input: NameField, sub: Subscription) {
        if let Some(e) = &mut self.edit {
            e.input = Some((input, sub));
        }
    }

    /// The text field, once made.
    pub(super) fn input(&self) -> Option<&Entity<TextInput>> {
        self.name_field().map(NameField::input)
    }

    /// The name being edited, once its field is made.
    pub(super) fn name_field(&self) -> Option<&NameField> {
        self.edit.as_ref()?.input.as_ref().map(|(field, _)| field)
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

    /// A reload replaced the listing (other item numbers): the rename of a listed item follows it by name; a renamed
    /// item that is gone ends it.
    pub(super) fn follow(&mut self, listing: &Listing) {
        let find = |name: &OsStr| listing.ixs().find(|&i| listing.os_name(i) == name && !listing[i].is_removed());
        if let Some(Edit { subject: Renamed::Listed(item), name, .. }) = &mut self.edit {
            match find(name) {
                Some(found) => *item = found,
                None => self.edit = None,
            }
        }
    }

    /// Ends a rename whose item is lost: a listed one that is not in the shown order `view` (filtered out,
    /// deleted), a picked one that is not what the shown view has `picked` now.
    pub(super) fn drop_if_lost(&mut self, view: &[ItemIx], picked: impl FnOnce() -> Vec<Item>) {
        let lost = match self.subject() {
            None => false,
            Some(Renamed::Listed(item)) => row_of(view, *item).is_none(),
            Some(Renamed::Picked(item)) => picked() != std::slice::from_ref(item),
        };
        if lost {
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
