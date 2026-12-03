//! What the changes on the Favorites page do to the list in the settings.

use super::super::parts::favorites::remove;
use crate::app_state::settings_store::SettingsStore;

use super::entries::{Apply, Op};
use filemar_core::navigation::{FavoriteId, Favorites as _, set_hidden};
use std::rc::Rc;

/// What the rows do to the favorites in the settings.
pub(super) fn apply() -> Apply<FavoriteId> {
    Rc::new(move |op, d, _, cx| {
        let case = filemar_platform::current().path_case();
        match op {
            Op::Show(id, show) => SettingsStore::update(cx, move |s| {
                let nav = &mut s.navigation;
                if let Some(favorite) = nav.favorites.iter().find(|f| f.id() == id) {
                    set_hidden(&mut nav.hidden_favorites, favorite.path(), !show, case);
                }
            }),
            Op::Move(id, to) => SettingsStore::update(cx, |s| {
                let list = &mut s.navigation.favorites;
                if let Some(from) = list.iter().position(|f| f.id() == id) {
                    list.move_to(from, to);
                }
            }),
            Op::Edit(_) => {}
            Op::Remove(id) => {
                let removed = remove(id, cx);
                d.parts_mut().favorites.removed_one(removed);
            }
        }
        cx.notify();
    })
}
