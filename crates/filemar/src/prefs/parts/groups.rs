//! The tab groups page's state: the name fields being edited (the tab bar shows each keystroke) and the window whose
//! groups are shown.

use crate::widgets::TextInput;
use crate::window_ref::WindowRef;
use filemar_core::session::GroupId;
use gpui::{Entity, Subscription};
use std::collections::HashMap;

#[derive(Default)]
pub(crate) struct GroupsPage {
    /// Name fields being edited, by group id.
    names: HashMap<GroupId, (Entity<TextInput>, Subscription)>,
    /// The window whose groups are shown (its id); `None` or a closed window: the one the settings are open in.
    shown: Option<WindowRef>,
}

impl GroupsPage {
    /// The window whose groups are shown, as chosen.
    pub(crate) fn shown(&self) -> Option<&WindowRef> {
        self.shown.as_ref()
    }

    /// Shows the groups of window `id`.
    pub(crate) fn show(&mut self, id: WindowRef) {
        self.shown = Some(id);
    }

    /// The name field of group `id`, if it is made.
    pub(crate) fn name_field(&self, id: &GroupId) -> Option<Entity<TextInput>> {
        self.names.get(id).map(|(field, _)| field.clone())
    }

    /// The name field made for group `id`.
    pub(crate) fn add_name_field(&mut self, id: GroupId, field: Entity<TextInput>, sub: Subscription) {
        self.names.insert(id, (field, sub));
    }

    /// Forgets the fields of groups that are gone.
    pub(crate) fn keep_only(&mut self, known: &[&GroupId]) {
        self.names.retain(|id, _| known.contains(&id));
    }
}
