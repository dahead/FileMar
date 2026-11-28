//! The state of "Own shells": the text fields of the shells in the settings.

use crate::widgets::TextInput;
use gpui::{Entity, Subscription};

/// The text fields of every shell (made for this many shells) and their subscriptions.
type Fields = (usize, Vec<[Entity<TextInput>; 3]>, Vec<Subscription>);

#[derive(Default)]
pub(crate) struct CustomShellsPage {
    fields: Option<Fields>,
}

impl CustomShellsPage {
    /// Drops the text fields (the settings were replaced or the list changed); they are made again when shown.
    pub(crate) fn forget_fields(&mut self) {
        self.fields = None;
    }

    /// Whether the fields are made for `count` shells.
    pub(crate) fn has_fields_for(&self, count: usize) -> bool {
        self.fields.as_ref().is_some_and(|(n, ..)| *n == count)
    }

    pub(crate) fn set_fields(&mut self, count: usize, fields: Vec<[Entity<TextInput>; 3]>, subs: Vec<Subscription>) {
        self.fields = Some((count, fields, subs));
    }

    /// The fields of each shell (name, program, arguments).
    pub(crate) fn fields(&self) -> &[[Entity<TextInput>; 3]] {
        self.fields.as_ref().map_or(&[], |(_, fields, _)| fields.as_slice())
    }
}
