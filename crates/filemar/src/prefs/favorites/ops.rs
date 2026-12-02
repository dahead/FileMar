//! What the changes on the Favorites page do to the list in the settings.

use super::super::parts::favorites::remove;
use crate::app_state::settings_store::SettingsStore;

use super::entries::{Apply, Op};
use filemar_core::navigation::{Favorites as _, set_hidden};
use std::rc::Rc;

/// What the rows do: `paths` are the entries as shown (the whole list, in its order).
pub(super) fn apply(paths: Rc<[String]>) -> Apply {
    Rc::new(move |op, d, _, cx| {
        let case = filemar_platform::current().path_case();
        match op {
            Op::Show(i, show) => {
                if let Some(path) = paths.get(i) {
                    let path = path.clone();
                    SettingsStore::update(cx, move |s| {
                        set_hidden(&mut s.navigation.hidden_favorites, &path, !show, case)
                    });
                }
            }
            Op::Move(from, to) => SettingsStore::update(cx, |s| _ = s.navigation.favorites.move_to(from, to)),
            Op::Edit(_) => {}
            Op::Remove(i) => {
                let removed = remove(i, cx);
                d.parts_mut().favorites.removed_one(removed);
            }
        }
        cx.notify();
    })
}
