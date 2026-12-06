//! The favorites page's state: an import or export running, its result, and the entry removed last (for "Undo");
//! with what removing, restoring and adding do to the favorites in the settings.

use super::super::msg::FavoritesDone as Done;
use crate::app_state::settings_store::SettingsStore;

pub(crate) use filemar_core::navigation::RemovedFavorite as Removed;
use filemar_core::navigation::{Favorite, FavoriteId};
use filemar_i18n::{t, tf};
use filemar_ui_base::notice::{Notice, Shown};
use gpui::App;

#[derive(Default)]
pub(crate) struct FavoritesPage {
    /// An import or export is running.
    busy: bool,
    /// The last result.
    message: Option<Shown>,
    /// The last removed entry ("Undo").
    removed: Option<Removed>,
}

impl FavoritesPage {
    /// An import or export starts.
    pub(crate) fn start(&mut self) {
        self.busy = true;
        self.message = None;
    }

    pub(crate) fn busy(&self) -> bool {
        self.busy
    }

    /// The last result.
    pub(crate) fn message(&self) -> Option<&Shown> {
        self.message.as_ref()
    }

    /// The entry removed last ("Undo").
    pub(crate) fn removed(&self) -> Option<&Removed> {
        self.removed.as_ref()
    }

    /// The entry removed last, taken for "Undo".
    pub(crate) fn take_removed(&mut self) -> Option<Removed> {
        self.removed.take()
    }

    /// An entry was removed (`None`: it was not there); the last result goes.
    pub(crate) fn removed_one(&mut self, removed: Option<Removed>) {
        self.removed = removed;
        self.message = None;
    }

    /// An import or export finished.
    pub(crate) fn done(&mut self, done: Done, cx: &mut App) {
        self.busy = false;
        let notice = match done {
            Done::Exported { to, entries } => Some(Notice::info(tf!("prefs.entries_saved", entries, to.display()))),
            Done::Imported(favorites) => {
                let total = favorites.len();
                let text = match (total, add(favorites, cx)) {
                    (0, _) => t("prefs.no_paths_found").to_owned(),
                    (_, 0) => t("prefs.all_them_list_already").to_owned(),
                    (total, added) if added == total => tf!("prefs.entries_added", added),
                    (total, added) => tf!("prefs.entries_added_were_list", added, total - added),
                };
                Some(Notice::info(text))
            }
            Done::Failed(e) => Some(Notice::error(tf!("common.did_not_work", e))),
            Done::Canceled => None,
        };
        self.message = notice.as_ref().map(Notice::shown);
    }
}

/// Removes favorite `id` (and forgets that it was hidden, so adding it again shows it).
pub(crate) fn remove(id: FavoriteId, cx: &mut App) -> Option<Removed> {
    let case = filemar_platform::current().path_case();
    SettingsStore::read(cx).navigation.favorites.get(id)?;
    let mut removed = None;
    SettingsStore::update(cx, |s| removed = s.navigation.favorites.take(id, case));
    removed
}

/// Puts a removed entry back where it was.
pub(crate) fn restore(removed: &Removed, cx: &mut App) {
    let case = filemar_platform::current().path_case();
    let removed = removed.clone();
    SettingsStore::update(cx, move |s| s.navigation.favorites.restore(removed, case));
}

/// Adds the favorites that are missing; returns how many were added.
pub(crate) fn add(new: Vec<Favorite>, cx: &mut App) -> usize {
    let case = filemar_platform::current().path_case();
    let mut added = 0;
    SettingsStore::update(cx, |s| {
        added = new.into_iter().filter(|f| s.navigation.favorites.add(f.clone(), case)).count()
    });
    added
}
