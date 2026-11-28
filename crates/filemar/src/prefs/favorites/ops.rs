//! What the changes on the Favorites page do to the list in the settings.

use super::super::rows::update_settings;
use super::entries::{Apply, Op};
use crate::shared::Shared;
use filemar_core::navigation::{Favorite, Favorites as _, set_hidden};
use gpui::App;
use std::rc::Rc;

/// An entry the user removed, for "Undo".
pub(super) struct Removed {
    pub(crate) favorite: Favorite,
    pub(crate) index: usize,
    pub(crate) hidden: bool,
}

/// Removes the favorite at `index` (and forgets that it was hidden, so adding it again shows it).
fn remove(index: usize, cx: &mut App) -> Option<Removed> {
    let case = filemar_platform::current().path_case();
    let settings = &Shared::get(cx).settings();
    let favorite = settings.favorites.get(index)?.clone();
    let hidden = filemar_core::navigation::is_hidden(&settings.hidden_favorites, favorite.path(), case);
    let path = favorite.path().to_owned();
    update_settings(cx, |s| {
        s.favorites.remove_path(&path, case);
        set_hidden(&mut s.hidden_favorites, &path, false, case);
    });
    Some(Removed { favorite, index, hidden })
}

/// Puts a removed entry back where it was.
pub(super) fn restore(removed: &Removed, cx: &mut App) {
    let case = filemar_platform::current().path_case();
    let (favorite, index, hidden) = (removed.favorite.clone(), removed.index, removed.hidden);
    update_settings(cx, move |s| {
        if !s.favorites.contains_path(favorite.path(), case) {
            set_hidden(&mut s.hidden_favorites, favorite.path(), hidden, case);
            s.favorites.insert(index.min(s.favorites.len()), favorite);
        }
    });
}

/// Adds the favorites that are missing; returns how many were added.
pub(super) fn add(new: Vec<Favorite>, cx: &mut App) -> usize {
    let case = filemar_platform::current().path_case();
    let mut added = 0;
    update_settings(cx, |s| added = new.into_iter().filter(|f| s.favorites.add(f.clone(), case)).count());
    added
}

/// What the rows do: `paths` are the entries as shown (the whole list, in its order).
pub(super) fn apply(paths: Rc<[String]>) -> Apply {
    Rc::new(move |op, d, _, cx| {
        let case = filemar_platform::current().path_case();
        match op {
            Op::Show(i, show) => {
                if let Some(path) = paths.get(i) {
                    let path = path.clone();
                    update_settings(cx, move |s| set_hidden(&mut s.hidden_favorites, &path, !show, case));
                }
            }
            Op::Move(from, to) => update_settings(cx, |s| _ = s.favorites.move_to(from, to)),
            Op::Edit(_) => {}
            Op::Remove(i) => {
                d.favorites.removed = remove(i, cx);
                d.favorites.message = None;
            }
        }
        cx.notify();
    })
}
