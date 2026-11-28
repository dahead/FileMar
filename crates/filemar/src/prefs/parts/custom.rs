//! The custom commands page's state: the command whose details are open with their text fields, and the command
//! deleted last (for "Undo").

use crate::widgets::TextInput;
use filemar_core::custom_commands::CustomCommand;
use gpui::{Entity, Subscription};

/// The text fields of one command (by its position), with their subscriptions.
type Fields = (usize, Vec<Entity<TextInput>>, Vec<Subscription>);

#[derive(Default)]
pub(crate) struct CustomPage {
    /// The command whose details are shown.
    expanded: Option<usize>,
    /// The last deleted command and where it was (offered for undo).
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

    pub(crate) fn expanded(&self) -> Option<usize> {
        self.expanded
    }

    pub(crate) fn deleted(&self) -> Option<&(usize, CustomCommand)> {
        self.deleted.as_ref()
    }

    /// Shows the details of command `i` (`None`: none).
    pub(crate) fn set_expanded(&mut self, i: Option<usize>) {
        self.expanded = i;
    }

    /// The text fields of command `i`, if they are made.
    pub(crate) fn fields_of(&self, i: usize) -> Option<Vec<Entity<TextInput>>> {
        self.fields.as_ref().filter(|(at, ..)| *at == i).map(|(_, fields, _)| fields.clone())
    }

    /// The text fields made for command `i`.
    pub(crate) fn set_fields(&mut self, i: usize, fields: Vec<Entity<TextInput>>, subs: Vec<Subscription>) {
        self.fields = Some((i, fields, subs));
    }

    /// A new command at `at` with its details open.
    pub(crate) fn added(&mut self, at: usize) {
        self.expanded = Some(at);
        self.fields = None;
    }

    /// The command deleted last, taken for "Undo".
    pub(crate) fn take_deleted(&mut self) -> Option<(usize, CustomCommand)> {
        self.deleted.take()
    }

    /// Commands `a` and `b` swapped places; open details follow their command.
    pub(crate) fn swapped(&mut self, a: usize, b: usize) {
        self.expanded = self.expanded.map(|e| {
            if e == a {
                b
            } else if e == b {
                a
            } else {
                e
            }
        });
        self.fields = None;
    }

    /// The command at the given position was deleted (offered for undo); the details close.
    pub(crate) fn removed(&mut self, deleted: Option<(usize, CustomCommand)>) {
        self.deleted = deleted;
        self.expanded = None;
        self.fields = None;
    }
}
