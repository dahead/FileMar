//! What the changes on the Pinned, Favorites and Bookmarks pages do to the lists. Pinned is filemar's own list in
//! the settings, or Explorer's Quick access where the platform has system pins (removing unpins there, the order
//! is Explorer's); Favorites are two lists in the settings (folders and files); Bookmarks are the system's file,
//! edited on a worker (`sidebar::SystemBookmarks`).

use super::super::rows::update_settings;
use super::entries::{Apply, Op};
use crate::shared::Shared;
use filemar_core::history::FolderList as _;
use filemar_core::places::PlaceList;
use filemar_platform::BookmarkEdit;
use gpui::{App, BorrowAppContext as _};
use std::path::PathBuf;
use std::rc::Rc;

/// One list as the pages edit it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Pinned,
    FavoriteFolders,
    FavoriteFiles,
    Bookmarks,
}

impl Kind {
    /// The list whose entries the navigation pane may leave out.
    pub fn list(self) -> PlaceList {
        match self {
            Kind::Pinned => PlaceList::Pinned,
            Kind::FavoriteFolders | Kind::FavoriteFiles => PlaceList::Favorites,
            Kind::Bookmarks => PlaceList::Bookmarks,
        }
    }
}

/// An entry the user removed, for "Undo".
pub struct Removed {
    pub kind: Kind,
    pub path: String,
    pub index: usize,
    pub hidden: bool,
}

/// Changes the list in the settings, if `kind` is one (else false: the system keeps it), saves and repaints.
fn edit_own(kind: Kind, cx: &mut App, f: impl FnOnce(&mut Vec<String>)) -> bool {
    let system_pins = Shared::get(cx).pins.active();
    let changed = cx.update_global::<Shared, _>(|shared, _| {
        let list = match kind {
            Kind::Pinned if !system_pins => &mut shared.settings.pinned_folders,
            Kind::FavoriteFolders => &mut shared.settings.favorites,
            Kind::FavoriteFiles => &mut shared.settings.favorite_files,
            Kind::Pinned | Kind::Bookmarks => return false,
        };
        f(list);
        shared.save_settings();
        true
    });
    if changed {
        cx.refresh_windows();
    }
    changed
}

/// Moves the entry at `from` to `to`.
pub fn move_entry(kind: Kind, paths: &[String], from: usize, to: usize, cx: &mut App) {
    if edit_own(kind, cx, |list| _ = list.move_to(from, to)) {
        return;
    }
    if kind == Kind::Bookmarks
        && let Some(path) = paths.get(from)
    {
        Shared::get(cx).bookmarks.edit(vec![BookmarkEdit::Move(PathBuf::from(path), to)]);
    }
}

/// Removes `path` from the list (and forgets that it was hidden, so adding it again shows it).
pub fn remove(kind: Kind, path: &str, cx: &mut App) {
    let case = Shared::get(cx).platform.path_case();
    if !edit_own(kind, cx, |list| _ = list.remove_folder(path, case)) {
        match kind {
            Kind::Pinned => Shared::get(cx).pins.set(PathBuf::from(path), false),
            Kind::Bookmarks => Shared::get(cx).bookmarks.edit(vec![BookmarkEdit::Remove(PathBuf::from(path))]),
            Kind::FavoriteFolders | Kind::FavoriteFiles => {}
        }
    }
    update_settings(cx, |s| s.hidden_places.set_hidden(kind.list(), path, false, case));
}

/// Puts a removed entry back where it was.
pub fn restore(removed: &Removed, cx: &mut App) {
    let case = Shared::get(cx).platform.path_case();
    let (path, index) = (removed.path.clone(), removed.index);
    let own = edit_own(removed.kind, cx, |list| {
        if !list.iter().any(|p| case.eq(p, &path)) {
            list.insert(index.min(list.len()), path.clone());
        }
    });
    if !own {
        let folder = PathBuf::from(&removed.path);
        match removed.kind {
            Kind::Pinned => Shared::get(cx).pins.set(folder, true),
            Kind::Bookmarks => Shared::get(cx)
                .bookmarks
                .edit(vec![BookmarkEdit::Add(vec![folder.clone()]), BookmarkEdit::Move(folder, index)]),
            Kind::FavoriteFolders | Kind::FavoriteFiles => {}
        }
    }
    let (list, hidden) = (removed.kind.list(), removed.hidden);
    let path = removed.path.clone();
    update_settings(cx, move |s| s.hidden_places.set_hidden(list, &path, hidden, case));
}

/// Adds imported paths that are missing; returns how many were added.
pub fn add(kind: Kind, paths: &[String], cx: &mut App) -> usize {
    let case = Shared::get(cx).platform.path_case();
    let mut added = 0;
    if edit_own(kind, cx, |list| added = paths.iter().filter(|p| list.add_folder(p, case)).count()) {
        return added;
    }
    let shared = Shared::get(cx);
    let present: Vec<String> = match kind {
        Kind::Pinned => {
            let pins = shared.pins.snapshot();
            pins.folders.iter().flatten().map(|p| p.to_string_lossy().into_owned()).collect()
        }
        Kind::Bookmarks => {
            shared.bookmarks.snapshot().entries.iter().map(|l| l.path.to_string_lossy().into_owned()).collect()
        }
        Kind::FavoriteFolders | Kind::FavoriteFiles => return 0,
    };
    let mut new: Vec<PathBuf> = Vec::new();
    for path in paths {
        if !present.iter().any(|p| case.eq(p, path)) && !new.iter().any(|n| case.eq(&n.to_string_lossy(), path)) {
            new.push(PathBuf::from(path));
        }
    }
    let count = new.len();
    if count > 0 {
        match kind {
            Kind::Pinned => shared.pins.set_many(new, true),
            _ => shared.bookmarks.edit(vec![BookmarkEdit::Add(new)]),
        }
    }
    count
}

/// What the rows of a list do: `paths` are the entries as shown.
pub fn apply(kind: Kind, paths: Rc<[String]>) -> Apply {
    Rc::new(move |op, d, cx| {
        let case = Shared::get(cx).platform.path_case();
        match op {
            Op::Show(i, show) => {
                if let Some(path) = paths.get(i) {
                    let path = path.clone();
                    update_settings(cx, move |s| s.hidden_places.set_hidden(kind.list(), &path, !show, case));
                }
            }
            Op::Move(from, to) => move_entry(kind, &paths, from, to, cx),
            Op::Remove(i) => {
                if let Some(path) = paths.get(i) {
                    let hidden = Shared::get(cx).settings.hidden_places.is_hidden(kind.list(), path, case);
                    remove(kind, path, cx);
                    d.places.removed = Some(Removed { kind, path: path.clone(), index: i, hidden });
                    d.places.message = None;
                }
            }
        }
        cx.notify();
    })
}
