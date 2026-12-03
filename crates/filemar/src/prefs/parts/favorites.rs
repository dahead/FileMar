//! The favorites page's state: an import or export running, its result, and the entry removed last (for "Undo");
//! with what removing, restoring and adding do to the favorites in the settings.

use super::super::msg::FavoritesDone as Done;
use crate::app_state::settings_store::SettingsStore;

use filemar_core::navigation::{Favorite, FavoriteId, Favorites as _, set_hidden};
use filemar_i18n::{t, tf};
use gpui::App;

#[derive(Default)]
pub(crate) struct FavoritesPage {
    /// An import or export is running.
    busy: bool,
    /// The last result: text, whether it is an error.
    message: Option<(String, bool)>,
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

    /// The last result: text, whether it is an error.
    pub(crate) fn message(&self) -> Option<(&str, bool)> {
        self.message.as_ref().map(|(text, error)| (text.as_str(), *error))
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
        self.message = match done {
            Done::Exported(path, n) => Some((tf!("prefs.entries_saved", n, path.display()), false)),
            Done::Imported(favorites) => {
                let total = favorites.len();
                let text = match (total, add(favorites, cx)) {
                    (0, _) => t("prefs.no_paths_found").to_owned(),
                    (_, 0) => t("prefs.all_them_list_already").to_owned(),
                    (total, added) if added == total => tf!("prefs.entries_added", added),
                    (total, added) => tf!("prefs.entries_added_were_list", added, total - added),
                };
                Some((text, false))
            }
            Done::Failed(e) => Some((tf!("common.did_not_work", e), true)),
            Done::Canceled => None,
        };
    }
}

/// An entry the user removed, for "Undo".
pub(crate) struct Removed {
    pub(crate) favorite: Favorite,
    pub(crate) index: usize,
    pub(crate) hidden: bool,
}

/// Removes favorite `id` (and forgets that it was hidden, so adding it again shows it).
pub(crate) fn remove(id: FavoriteId, cx: &mut App) -> Option<Removed> {
    let case = filemar_platform::current().path_case();
    let settings = SettingsStore::read(cx);
    let index = settings.navigation.favorites.iter().position(|f| f.id() == id)?;
    let favorite = settings.navigation.favorites[index].clone();
    let hidden = filemar_core::navigation::is_hidden(&settings.navigation.hidden_favorites, favorite.path(), case);
    let path = favorite.path().to_owned();
    SettingsStore::update(cx, |s| {
        s.navigation.favorites.remove_path(&path, case);
        set_hidden(&mut s.navigation.hidden_favorites, &path, false, case);
    });
    Some(Removed { favorite, index, hidden })
}

/// Puts a removed entry back where it was.
pub(crate) fn restore(removed: &Removed, cx: &mut App) {
    let case = filemar_platform::current().path_case();
    let (favorite, index, hidden) = (removed.favorite.clone(), removed.index, removed.hidden);
    SettingsStore::update(cx, move |s| {
        if !s.navigation.favorites.contains_path(favorite.path(), case) {
            set_hidden(&mut s.navigation.hidden_favorites, favorite.path(), hidden, case);
            s.navigation.favorites.insert(index.min(s.navigation.favorites.len()), favorite);
        }
    });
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
