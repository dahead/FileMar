//! The tags page's state: the name fields being edited, why a typed name was not taken, and the tag whose deletion
//! waits for its confirmation.

use super::super::hosts::TagHost;
use crate::app_state::settings_store::SettingsStore;
use crate::widgets::TextInput;
use filemar_core::tags;
use gpui::{App, Entity, Subscription};
use std::collections::HashMap;

#[derive(Default)]
pub(crate) struct TagsPage {
    /// Name fields by the tag's name when the field was made.
    names: HashMap<String, (Entity<TextInput>, Subscription)>,
    /// Why a typed name was not taken, by tag.
    problems: HashMap<String, &'static str>,
    /// The tag whose deletion waits for its confirmation.
    deleting: Option<String>,
}

impl TagsPage {
    /// The name field of `tag`, if it is made.
    pub(crate) fn name_field(&self, tag: &str) -> Option<Entity<TextInput>> {
        self.names.get(tag).map(|(field, _)| field.clone())
    }

    /// The name field made for `tag`.
    pub(crate) fn add_name_field(&mut self, tag: &str, field: Entity<TextInput>, sub: Subscription) {
        self.names.insert(tag.to_owned(), (field, sub));
    }

    /// Why the name last typed for `tag` was not taken.
    pub(crate) fn problem(&self, tag: &str) -> Option<&'static str> {
        self.problems.get(tag).copied()
    }

    /// The tag whose deletion waits for its confirmation.
    pub(crate) fn deleting(&self) -> Option<&str> {
        self.deleting.as_deref()
    }

    /// Asks in place whether to delete `tag` (`None`: no question).
    pub(crate) fn ask_delete(&mut self, tag: Option<String>) {
        self.deleting = tag;
    }

    /// Forgets the fields and problems of tags no longer in the list.
    pub(crate) fn keep_only(&mut self, known: &[&String]) {
        self.names.retain(|n, _| known.contains(&n));
        self.problems.retain(|n, _| known.contains(&n));
    }

    /// A name typed for the tag `old`: taken when it fits (the files follow), else the reason shows and the field
    /// gets the old name back. Returns whether the page changed (it redraws then).
    pub(crate) fn commit(
        &mut self,
        old: &str,
        typed: &str,
        field: &Entity<TextInput>,
        host: &dyn TagHost,
        window: &mut gpui::Window,
        cx: &mut App,
    ) -> bool {
        if typed == old {
            self.problems.remove(old);
            return false;
        }
        let defs = SettingsStore::read(cx).list.tags.clone().unwrap_or_default();
        let problem = tags::invalid_name(typed)
            .or_else(|| defs.iter().any(|d| d.name == typed).then_some(filemar_i18n::tr_mark!("tags.name_taken")));
        match problem {
            Some(problem) => {
                self.problems.insert(old.to_owned(), problem);
                field.update(cx, |f, cx| f.set_text(old, cx));
            }
            None => {
                self.problems.remove(old);
                self.names.remove(old);
                host.rename(old, typed, window, cx);
            }
        }
        true
    }
}
