//! What the changes on the Favorites page do to the list in the settings.

use super::super::parts::favorites::remove;
use crate::app_state::settings_store::SettingsStore;

use super::entries::{Apply, Op};
use filemar_core::navigation::FavoriteId;
use std::rc::Rc;

/// What the rows do to the favorites in the settings.
pub(super) fn apply() -> Apply<FavoriteId> {
    Rc::new(move |op, d, _, cx| {
        let case = filemar_platform::current().path_case();
        match op {
            Op::Show(id, show) => SettingsStore::update(cx, move |s| s.navigation.favorites.set_shown(id, show, case)),
            Op::Move(id, to) => SettingsStore::update(cx, |s| {
                let list = &mut s.navigation.favorites;
                if let Some(from) = list.index_of(id) {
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
