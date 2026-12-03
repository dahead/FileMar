//! The custom commands page's state: the command whose details are open with their text fields, and the command
//! deleted last (for "Undo").

use crate::widgets::TextInput;
use filemar_core::custom_commands::{CustomCommand, CustomCommandId};
use gpui::{Entity, Subscription};

/// The text fields of one command, with their subscriptions.
type Fields = (CustomCommandId, Vec<Entity<TextInput>>, Vec<Subscription>);

#[derive(Default)]
pub(crate) struct CustomPage {
    /// The command whose details are shown.
    expanded: Option<CustomCommandId>,
    /// The last deleted command and the position it had (offered for undo).
    deleted: Option<(usize, CustomCommand)>,
    fields: Option<Fields>,
}

impl CustomPage {
    /// Drops the text fields and closes the details (the settings were replaced).
    pub(crate) fn forget_fields(&mut self) {
        self.fields = None;
        self.expanded = None;
        self.deleted = None;
    }

    pub(crate) fn expanded(&self) -> Option<CustomCommandId> {
        self.expanded
    }

    pub(crate) fn deleted(&self) -> Option<&(usize, CustomCommand)> {
        self.deleted.as_ref()
    }

    /// Shows the details of command `id` (`None`: none).
    pub(crate) fn set_expanded(&mut self, id: Option<CustomCommandId>) {
        self.expanded = id;
    }

    /// The text fields of command `id`, if they are made.
    pub(crate) fn fields_of(&self, id: CustomCommandId) -> Option<Vec<Entity<TextInput>>> {
        self.fields.as_ref().filter(|(of, ..)| *of == id).map(|(_, fields, _)| fields.clone())
    }

    /// The text fields made for command `id`.
    pub(crate) fn set_fields(&mut self, id: CustomCommandId, fields: Vec<Entity<TextInput>>, subs: Vec<Subscription>) {
        self.fields = Some((id, fields, subs));
    }

    /// New command `id` with its details open.
    pub(crate) fn added(&mut self, id: CustomCommandId) {
        self.expanded = Some(id);
        self.fields = None;
    }

    /// The command deleted last, taken for "Undo".
    pub(crate) fn take_deleted(&mut self) -> Option<(usize, CustomCommand)> {
        self.deleted.take()
    }

    /// A command was deleted from the given position (offered for undo); the details close.
    pub(crate) fn removed(&mut self, deleted: Option<(usize, CustomCommand)>) {
        self.deleted = deleted;
        self.expanded = None;
        self.fields = None;
    }
}
