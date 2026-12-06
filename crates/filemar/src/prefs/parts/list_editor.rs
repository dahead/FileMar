//! The state of a list the user edits on a settings page (custom commands, own shells, folder programs, saved
//! searches): the text fields of each record, made when first shown and known by the record's id, the record whose
//! details are open, and the record removed last (for "Undo").

use crate::widgets::TextInput;
use filemar_core::records::{Identified, Taken};
use gpui::{Entity, Subscription};

/// The text fields of one record, with their subscriptions.
struct RecordFields<I> {
    id: I,
    inputs: Vec<Entity<TextInput>>,
    _subs: Vec<Subscription>,
}

pub(crate) struct ListEditor<T: Identified> {
    fields: Vec<RecordFields<T::Id>>,
    /// The record whose details are shown.
    expanded: Option<T::Id>,
    /// The record removed last.
    removed: Option<Taken<T>>,
}

impl<T: Identified> Default for ListEditor<T> {
    fn default() -> Self {
        ListEditor { fields: Vec::new(), expanded: None, removed: None }
    }
}

impl<T: Identified> ListEditor<T> {
    /// Drops the text fields, closes the details and forgets the removed record (the settings were replaced: fields
    /// made from the old values would show those).
    pub(crate) fn forget(&mut self) {
        self.fields.clear();
        self.expanded = None;
        self.removed = None;
    }

    /// The text fields of record `id`, if they are made.
    pub(crate) fn fields_of(&self, id: T::Id) -> Option<Vec<Entity<TextInput>>> {
        self.fields.iter().find(|f| f.id == id).map(|f| f.inputs.clone())
    }

    /// The text fields made for record `id`.
    pub(crate) fn add_fields(&mut self, id: T::Id, inputs: Vec<Entity<TextInput>>, subs: Vec<Subscription>) {
        self.fields.retain(|f| f.id != id);
        self.fields.push(RecordFields { id, inputs, _subs: subs });
    }

    /// The record whose details are shown.
    pub(crate) fn expanded(&self) -> Option<T::Id> {
        self.expanded
    }

    /// Shows the details of record `id` (`None`: of none).
    pub(crate) fn set_expanded(&mut self, id: Option<T::Id>) {
        self.expanded = id;
    }

    /// The record removed last ("Undo").
    pub(crate) fn removed(&self) -> Option<&Taken<T>> {
        self.removed.as_ref()
    }

    /// The record removed last, taken for "Undo".
    pub(crate) fn take_removed(&mut self) -> Option<Taken<T>> {
        self.removed.take()
    }

    /// A record was removed (offered for undo): its fields go, and its details close.
    pub(crate) fn removed_one(&mut self, taken: Taken<T>) {
        let id = taken.record().id();
        self.fields.retain(|f| f.id != id);
        if self.expanded == Some(id) {
            self.expanded = None;
        }
        self.removed = Some(taken);
    }
}
