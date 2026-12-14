//! The tags page's state: the name fields being edited, why a typed name was not taken, the tag whose deletion
//! waits for its confirmation, each by the tag's id, and the color dialog open for a tag.

use super::super::hosts::TagHost;
use crate::app_state::settings_store::SettingsStore;
use crate::widgets::TextInput;
use crate::widgets::color_pick::ColorPick;
use filemar_core::tags::TagNameProblem;
use filemar_fs::tags::TagId;
use gpui::{App, Entity, Subscription};
use std::collections::HashMap;

#[derive(Default)]
pub(crate) struct TagsPage {
    /// Name fields by the tag they were made for.
    names: HashMap<TagId, (Entity<TextInput>, Subscription)>,
    /// Why a typed name was not taken, by tag.
    problems: HashMap<TagId, TagNameProblem>,
    /// The tag whose deletion waits for its confirmation.
    deleting: Option<TagId>,
    /// The color dialog, while it is open for a tag.
    picker: Option<ColorPick>,
}

impl TagsPage {
    /// The name field of `tag`, if it is made.
    pub(crate) fn name_field(&self, tag: &TagId) -> Option<Entity<TextInput>> {
        self.names.get(tag).map(|(field, _)| field.clone())
    }

    /// The name field made for `tag`.
    pub(crate) fn add_name_field(&mut self, tag: TagId, field: Entity<TextInput>, sub: Subscription) {
        self.names.insert(tag, (field, sub));
    }

    /// Why the name last typed for `tag` was not taken.
    pub(crate) fn problem(&self, tag: &TagId) -> Option<TagNameProblem> {
        self.problems.get(tag).copied()
    }

    /// The open color dialog.
    pub(crate) fn picker(&self) -> Option<&ColorPick> {
        self.picker.as_ref()
    }

    /// Shows `picker` (`None`: closes it).
    pub(crate) fn set_picker(&mut self, picker: Option<ColorPick>) {
        self.picker = picker;
    }

    /// The tag whose deletion waits for its confirmation.
    pub(crate) fn deleting(&self) -> Option<&TagId> {
        self.deleting.as_ref()
    }

    /// Asks in place whether to delete `tag` (`None`: no question).
    pub(crate) fn ask_delete(&mut self, tag: Option<TagId>) {
        self.deleting = tag;
    }

    /// Forgets the fields and problems of tags no longer in the list.
    pub(crate) fn keep_only(&mut self, known: &[TagId]) {
        self.names.retain(|t, _| known.contains(t));
        self.problems.retain(|t, _| known.contains(t));
    }

    /// A name typed for the tag `old`: taken when it fits (the files follow), else the reason shows and the field
    /// gets the old name back. Returns whether the page changed (it redraws then).
    pub(crate) fn commit(
        &mut self,
        old: &TagId,
        typed: &str,
        field: &Entity<TextInput>,
        host: &dyn TagHost,
        window: &mut gpui::Window,
        cx: &mut App,
    ) -> bool {
        if typed == old.name().as_str() {
            self.problems.remove(old);
            return false;
        }
        let checked = SettingsStore::read(cx).list.tags.clone().unwrap_or_default().check_name(Some(old), typed);
        match checked {
            Err(problem) => {
                self.problems.insert(old.clone(), problem);
                field.update(cx, |f, cx| f.set_text(old.name().as_str(), cx));
            }
            Ok(name) => {
                self.problems.remove(old);
                self.names.remove(old);
                host.rename(old, &name, window, cx);
            }
        }
        true
    }
}
