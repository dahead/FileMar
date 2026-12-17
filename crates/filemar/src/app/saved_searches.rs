//! Saved searches in the window: the commands (new, edit, delete; the item actions part owns them, these functions take
//! only the window's context), the dialog, storing them with undo (Ctrl+Z brings a deleted or changed search back), the
//! "Saved searches" submenu of the Go menu and the menu of a saved search's row in the navigation pane. A new search is
//! filled in from what the tab shows: its folder, its search text and its quick filters.

use super::Root;
use super::dialog;
use super::dialog::{Ask, Kind};
use super::file_ops;
use super::item_actions;
use super::item_actions::ItemActions;
use super::nav_pane;
use super::part::{WinCx, WinRead, WindowRequest};
use super::workspace;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::{Cmd, Command};
use crate::dialogs::DialogMode;
use crate::dialogs::saved_search::{SavedSearchDialog, SavedSearchEvent};
use crate::list::FileList;
use crate::prefs::SavedSearchHost;
use crate::sidebar::Row;
use crate::widgets::dialog_size::DialogSize;
use filemar_core::undo::{SavedSearchChange, UndoEntry};
use filemar_fs::listing::{ExtList, NamePatterns};
use filemar_fs::path::{Place, SearchView};
use filemar_fs::search::{self, ContentQuery, SavedSearch, SavedSearchId, SearchRoot};
use filemar_i18n::t;
use filemar_ui_base::keys::AsKeystroke;
use filemar_ui_base::notice::Notice;
use gpui::{App, AppContext as _, Context, Entity, WeakEntity, Window};
use gpui_popup_menu::{MenuEntry, MenuItem, Submenu};
use std::rc::Rc;

/// Whether a saved search command can run now (Edit and Delete: the active tab shows a saved search).
pub(super) fn saved_search_enabled(cmd: Cmd, read: WinRead<'_>, cx: &App) -> Option<bool> {
    match cmd {
        Cmd::NewSavedSearch => Some(true),
        Cmd::EditSavedSearch | Cmd::DeleteSavedSearch => Some(shown(read, cx).is_some()),
        _ => None,
    }
}

pub(super) fn run_saved_search(cmd: Cmd, size: DialogSize, wcx: &mut WinCx<'_, '_>) {
    match cmd {
        Cmd::NewSavedSearch => {
            let draft = draft(wcx.read.active_list(), wcx.cx);
            search_dialog(draft, DialogMode::New, ReturnTo::Window, size, wcx);
        }
        Cmd::EditSavedSearch => {
            if let Some(id) = shown(wcx.read, wcx.cx) {
                edit_search(id, size, wcx);
            }
        }
        Cmd::DeleteSavedSearch => {
            if let Some(id) = shown(wcx.read, wcx.cx) {
                delete_search(id, wcx);
            }
        }
        _ => {}
    }
}

/// The dialog for the stored search `id`, `size` large.
pub(super) fn edit_search(id: SavedSearchId, size: DialogSize, wcx: &mut WinCx<'_, '_>) {
    let saved = search::saved_by_id(&SettingsStore::read(wcx.cx).search.saved_searches, id).cloned();
    if let Some(search) = saved {
        search_dialog(search, DialogMode::Edit, ReturnTo::Window, size, wcx);
    }
}

/// Where the keyboard returns when the saved search dialog closes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ReturnTo {
    /// The window that opened it.
    Window,
    /// The settings' list of saved searches, which opened it and shows again.
    Settings,
}

/// The dialog for a new or a stored `search`, `size` large.
fn search_dialog(search: SavedSearch, mode: DialogMode, back: ReturnTo, size: DialogSize, wcx: &mut WinCx<'_, '_>) {
    let window = &mut *wcx.window;
    let dialog = wcx.cx.new(|cx| SavedSearchDialog::new(search, mode, size, window, cx));
    let answer = move |part: &mut ItemActions, e: &SavedSearchEvent, wcx: &mut WinCx<'_, '_>| {
        wcx.request(WindowRequest::CloseDialog);
        match e {
            SavedSearchEvent::Save { search, size } => {
                part.set_saved_search_size(*size);
                store_search((**search).clone(), mode, wcx);
            }
            SavedSearchEvent::Cancel { size } => part.set_saved_search_size(*size),
        }
        if back == ReturnTo::Settings {
            let at = crate::prefs::SettingsSection::SavedSearches;
            wcx.later(dialog::at, move |d, wcx| d.open_settings(at, wcx));
        }
    };
    let cancel = |d: &SavedSearchDialog| Some(d.cancelled());
    let ask = Ask::new(dialog, Kind::Other, false, cancel, item_actions::at, answer);
    wcx.request(WindowRequest::Dialog(ask));
}

/// Stores a new or edited search (undoable); a new one is shown in the active tab, the views of an edited one
/// follow by themselves.
pub(super) fn store_search(search: SavedSearch, mode: DialogMode, wcx: &mut WinCx<'_, '_>) {
    let place = Place::SavedSearch(SearchView::of(search.id));
    let (mut before, mut index) = (None, 0);
    SettingsStore::change(wcx.cx, |s| {
        let list = &mut s.search.saved_searches;
        before = search::saved_by_id(list, search.id).cloned().map(Box::new);
        index = search::upsert_saved(list, search.clone());
    });
    let after = Box::new(search);
    let change = match before {
        Some(before) => SavedSearchChange::Edited { before, after },
        None => SavedSearchChange::Added(after),
    };
    let entry = UndoEntry::SavedSearch { change, index };
    wcx.later(file_ops::at, move |t, wcx| t.record_undo(entry, wcx));
    wcx.cx.refresh_windows();
    if mode == DialogMode::New {
        wcx.later(workspace::at, move |w, wcx| w.go(place, wcx));
    }
}

/// Deletes the saved search `id` (undoable, the status bar says how).
pub(super) fn delete_search(id: SavedSearchId, wcx: &mut WinCx<'_, '_>) {
    let mut removed = None;
    SettingsStore::change_if(wcx.cx, |s| {
        let list = &mut s.search.saved_searches;
        let Some(i) = list.iter().position(|x| x.id == id) else { return false };
        removed = Some((i, list.remove(i)));
        true
    });
    let Some((index, search)) = removed else { return };
    let search_name = search.name.clone();
    wcx.later(file_ops::at, move |t, wcx| {
        t.record_undo(UndoEntry::SavedSearch { change: SavedSearchChange::Deleted(Box::new(search)), index }, wcx)
    });
    wcx.cx.refresh_windows();
    let undo = crate::commands::keymap::shortcut_label(Cmd::Undo, wcx.cx)
        .unwrap_or_else(|| Command::get(Cmd::Undo).text().into());
    let name = &search_name;
    wcx.request(WindowRequest::Message(Notice::info(filemar_i18n::tf!("saved_search.deleted", name, undo))));
}

/// `place` opened from a tab that shows `from`: the view of a saved search without a folder of its own takes the
/// folder shown there (it searches that one); every other place stays as it is.
pub(super) fn opened_from(place: Place, from: &Place, cx: &App) -> Place {
    match place {
        Place::SavedSearch(SearchView { id, shown: None })
            if search::saved_by_id(&SettingsStore::read(cx).search.saved_searches, id)
                .is_some_and(|s| s.folder == SearchRoot::Shown) =>
        {
            Place::SavedSearch(SearchView { id, shown: from.search_base().cloned() })
        }
        place => place,
    }
}

/// The saved search the active tab shows, while it exists.
fn shown(read: WinRead<'_>, cx: &App) -> Option<SavedSearchId> {
    shown_id(read).filter(|&id| search::saved_by_id(&SettingsStore::read(cx).search.saved_searches, id).is_some())
}

/// The saved search the active tab shows.
fn shown_id(read: WinRead<'_>) -> Option<SavedSearchId> {
    match read.tabs().strip().active_tab().place() {
        Place::SavedSearch(view) => Some(view.id),
        _ => None,
    }
}

/// Undo or redo of a saved search step: the search after the change leaves the list, the one before comes back
/// where it stood.
pub(super) fn put_back(change: &SavedSearchChange, index: usize, cx: &mut App) {
    let (before, after) = (change.before(), change.after());
    SettingsStore::change(cx, |s| {
        let list = &mut s.search.saved_searches;
        let at = after.and_then(|a| list.iter().position(|x| x.id == a.id));
        if let Some(i) = at {
            list.remove(i);
        }
        if let Some(b) = before.filter(|b| search::saved_by_id(list, b.id).is_none()) {
            list.insert(at.unwrap_or(index).min(list.len()), b.clone());
        }
    });
    cx.refresh_windows();
}

/// A new search from what the active tab shows: its folder (a saved search's view: a copy of that search; no folder
/// on this computer: the folder shown where it is opened), its search text and quick filters, hidden items as shown.
fn draft(list: Option<Entity<FileList>>, cx: &App) -> SavedSearch {
    let mut draft = SavedSearch { hidden: SettingsStore::read(cx).list.show_hidden, ..SavedSearch::default() };
    let Some(list) = list else { return draft };
    let l = list.read(cx);
    if let Some(shown) = l.shown_saved_search() {
        return SavedSearch { id: SavedSearchId::new(), name: String::new(), ..shown.clone() };
    }
    draft.folder = l.place().and_then(Place::local_folder).cloned().map_or(SearchRoot::Shown, SearchRoot::Folder);
    let find = l.find();
    let text = find.text().trim().to_owned();
    match l.search_scope() {
        Some(crate::list::Scope::Contents { subfolders }) => {
            draft.content = ContentQuery::new(&text);
            draft.subfolders = subfolders;
        }
        Some(_) => draft.name_patterns = NamePatterns::new(&text),
        // A filter of this folder alone.
        None if !text.is_empty() => {
            draft.name_patterns = NamePatterns::new(&text);
            draft.subfolders = false;
        }
        None => {}
    }
    let quick = find.quick();
    draft.kind = quick.kind;
    draft.extensions = quick.extension.clone().map(ExtList::one).unwrap_or_default();
    draft.min_size = quick.min_size.into();
    draft.modified = quick.age.into();
    draft
}

/// "Saved searches ▸" at the end of the Go menu: one entry per search (the shown one checked).
pub(super) fn go_menu(read: WinRead<'_>, cx: &mut Context<Root>) -> Vec<MenuEntry> {
    let list = &SettingsStore::read(cx).search.saved_searches;
    if list.is_empty() {
        return Vec::new();
    }
    let shown = shown_id(read);
    let entity = cx.entity();
    let entries = list
        .iter()
        .map(|s| {
            let (entity, place) = (entity.clone(), Place::SavedSearch(SearchView::of(s.id)));
            MenuItem::new(s.name.clone(), move |window, cx| {
                entity
                    .update(cx, |root, cx| root.with_part(workspace::at, window, cx, |w, wcx| w.go(place.clone(), wcx)))
            })
            .checked(shown == Some(s.id))
            .into()
        })
        .collect();
    vec![MenuEntry::Separator, Submenu::new(t("common.saved_searches"), entries).into()]
}

/// The menu of the row of the saved search `id`: show it (here or in a new tab), rename it in place, edit, move (`moves`),
/// delete.
pub(super) fn row_menu(row: &Row, id: SavedSearchId, moves: Vec<MenuEntry>, cx: &mut Context<Root>) -> Vec<MenuEntry> {
    let entity = cx.entity();
    let run = |f: fn(&mut Root, SavedSearchId, &mut Window, &mut Context<Root>)| {
        let entity = entity.clone();
        move |window: &mut Window, cx: &mut App| entity.update(cx, |root, cx| f(root, id, window, cx))
    };
    let Some(place) = row.place() else { return Vec::new() };
    let (here, tab) = (place.clone(), place);
    let (go, new_tab, rename) = (entity.clone(), entity.clone(), entity.clone());
    let renamed = row.clone();
    let mut entries = vec![
        MenuItem::new(Command::get(Cmd::Open).text(), move |window, cx| {
            go.update(cx, |root, cx| root.with_part(workspace::at, window, cx, |w, wcx| w.go(here.clone(), wcx)));
        })
        .into(),
        MenuItem::new(Command::get(Cmd::OpenInNewTab).text(), move |window, cx| {
            new_tab.update(cx, |root, cx| {
                root.with_part(workspace::at, window, cx, |w, wcx| w.open_in_new_tab(tab.clone(), wcx))
            });
        })
        .into(),
        MenuEntry::Separator,
        MenuItem::new(Command::get(Cmd::Rename).text(), move |window, cx| {
            rename.update(cx, |root, cx| {
                root.with_part(nav_pane::at, window, cx, |p, wcx| p.start_rename(&renamed, wcx))
            });
        })
        .shortcut(crate::commands::keymap::applying(Cmd::Rename, cx).map(AsKeystroke::keystroke))
        .into(),
        MenuItem::new(
            Command::get(Cmd::EditSavedSearch).text(),
            run(|root, id, window, cx| {
                root.with_part(item_actions::at, window, cx, |part, wcx| {
                    edit_search(id, part.saved_search_size(), wcx)
                });
            }),
        )
        .into(),
    ];
    entries.extend(moves);
    entries.push(MenuEntry::Separator);
    entries.push(
        MenuItem::new(
            Command::get(Cmd::DeleteSavedSearch).text(),
            run(|root, id, window, cx| {
                root.with_part(item_actions::at, window, cx, |_, wcx| delete_search(id, wcx));
            }),
        )
        .shortcut(crate::commands::keymap::applying(Cmd::Delete, cx).map(AsKeystroke::keystroke))
        .into(),
    );
    entries
}

/// The window's [`SavedSearchHost`] for Settings → Navigation pane: the settings close for the dialog and open
/// again afterwards.
pub(super) fn window_saved_searches(root: WeakEntity<Root>) -> Rc<dyn SavedSearchHost> {
    Rc::new(WindowSavedSearches(root))
}

struct WindowSavedSearches(WeakEntity<Root>);

impl SavedSearchHost for WindowSavedSearches {
    fn edit(&self, id: Option<SavedSearchId>, window: &mut Window, cx: &mut App) {
        let _ = self.0.update(cx, |root, cx| {
            let (search, mode) = match id {
                Some(id) => {
                    (search::saved_by_id(&SettingsStore::read(cx).search.saved_searches, id).cloned(), DialogMode::Edit)
                }
                None => (Some(draft(root.win_read().active_list(), cx)), DialogMode::New),
            };
            let Some(search) = search else { return };
            root.ask(WindowRequest::CloseDialog, window, cx);
            root.with_part(item_actions::at, window, cx, |part, wcx| {
                search_dialog(search, mode, ReturnTo::Settings, part.saved_search_size(), wcx);
            });
        });
    }
}
