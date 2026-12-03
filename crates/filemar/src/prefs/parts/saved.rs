//! The saved search removed last on the Navigation pane page (for "Undo"), with what removing and restoring do to the
//! saved searches in the settings.

use crate::app_state::settings_store::SettingsStore;

use filemar_fs::search::{SavedSearch, SavedSearchId};
use gpui::App;

/// A search the user removed here, for "Undo".
pub(crate) struct Removed {
    search: SavedSearch,
    index: usize,
}

impl Removed {
    /// The removed search's name.
    pub(crate) fn name(&self) -> &str {
        &self.search.name
    }
}

/// Removes search `id`.
pub(crate) fn remove(id: SavedSearchId, cx: &mut App) -> Option<Removed> {
    let mut removed = None;
    SettingsStore::update(cx, |s| {
        if let Some(index) = s.search.saved_searches.iter().position(|x| x.id == id) {
            removed = Some(Removed { search: s.search.saved_searches.remove(index), index });
        }
    });
    removed
}

/// Puts a removed search back where it was (unless one with its id came back meanwhile).
pub(crate) fn restore(removed: Removed, cx: &mut App) {
    SettingsStore::update(cx, move |s| {
        let list = &mut s.search.saved_searches;
        if !list.iter().any(|x| x.id == removed.search.id) {
            list.insert(removed.index.min(list.len()), removed.search);
        }
    });
}
