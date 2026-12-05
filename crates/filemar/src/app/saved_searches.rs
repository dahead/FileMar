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
use crate::widgets::menu::MenuEntry;
use filemar_core::undo::UndoEntry;
use filemar_fs::listing::{Age, MinSize};
use filemar_fs::path::Place;
use filemar_fs::search::{self, Modified, Period, SavedSearch, SavedSearchId, SizeLimit, SizeUnit};
use filemar_i18n::t;
use gpui::{App, AppContext as _, Context, Entity, WeakEntity, Window};
use std::rc::Rc;

/// Whether a saved search command can run now (Edit and Delete: the active tab shows a saved search).
pub(super) fn saved_search_enabled(cmd: Cmd, read: WinRead<'_>, cx: &App) -> Option<bool> {
    match cmd {
        Cmd::NewSavedSearch => Some(true),
        Cmd::EditSavedSearch | Cmd::DeleteSavedSearch => Some(shown_name(read, cx).is_some()),
        _ => None,
    }
}

pub(super) fn run_saved_search(cmd: Cmd, wcx: &mut WinCx<'_, '_>) {
    match cmd {
        Cmd::NewSavedSearch => {
            let draft = draft(wcx.read.active_list(), wcx.cx);
            search_dialog(draft, DialogMode::New, ReturnTo::Window, wcx);
        }
        Cmd::EditSavedSearch => {
            if let Some(name) = shown_name(wcx.read, wcx.cx) {
                edit_search(&name, wcx);
            }
        }
        Cmd::DeleteSavedSearch => {
            if let Some(name) = shown_name(wcx.read, wcx.cx) {
                delete_search(&name, wcx);
            }
        }
        _ => {}
    }
}

/// The dialog for the stored search `name`.
pub(super) fn edit_search(name: &str, wcx: &mut WinCx<'_, '_>) {
    let saved = search::saved_by_name(&SettingsStore::read(wcx.cx).search.saved_searches, name).cloned();
    if let Some(search) = saved {
        search_dialog(search, DialogMode::Edit, ReturnTo::Window, wcx);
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

/// The dialog for a new or a stored `search`.
fn search_dialog(search: SavedSearch, mode: DialogMode, back: ReturnTo, wcx: &mut WinCx<'_, '_>) {
    let window = &mut *wcx.window;
    let dialog = wcx.cx.new(|cx| SavedSearchDialog::new(search, mode, window, cx));
    let answer = move |_: &mut ItemActions, e: &SavedSearchEvent, wcx: &mut WinCx<'_, '_>| {
        wcx.request(WindowRequest::CloseDialog);
        if let SavedSearchEvent::Save(search) = e {
            store_search((**search).clone(), mode, wcx);
        }
        if back == ReturnTo::Settings {
            let section = Some(crate::prefs::SAVED_SEARCHES_SECTION);
            wcx.later(dialog::at, move |d, wcx| d.open_settings(crate::prefs::Page::Navigation, section, wcx));
        }
    };
    let cancel = |_: &SavedSearchDialog| Some(SavedSearchEvent::Cancel);
    let ask = Ask::new(dialog, Kind::Other, false, cancel, item_actions::at, answer);
    wcx.request(WindowRequest::Dialog(ask));
}

/// Stores a new or edited search (undoable); a new one is shown in the active tab, the views of an edited one
/// follow by themselves.
pub(super) fn store_search(search: SavedSearch, mode: DialogMode, wcx: &mut WinCx<'_, '_>) {
    let place = Place::SavedSearch(search.id);
    let (mut before, mut index) = (None, 0);
    SettingsStore::change(wcx.cx, |s| {
        let list = &mut s.search.saved_searches;
        before = search::saved_by_id(list, search.id).cloned().map(Box::new);
        index = search::upsert_saved(list, search.clone());
    });
    let entry = UndoEntry::SavedSearch { before, after: Some(Box::new(search)), index };
    wcx.later(file_ops::at, move |t, wcx| t.record_undo(entry, wcx));
    wcx.cx.refresh_windows();
    if mode == DialogMode::New {
        wcx.later(workspace::at, move |w, wcx| w.go(place, wcx));
    }
}

/// Deletes the saved search `name` (undoable, the status bar says how).
pub(super) fn delete_search(name: &str, wcx: &mut WinCx<'_, '_>) {
    let mut removed = None;
    SettingsStore::change_if(wcx.cx, |s| {
        let list = &mut s.search.saved_searches;
        let Some(i) = list.iter().position(|x| x.name == name) else { return false };
        removed = Some((i, list.remove(i)));
        true
    });
    let Some((index, search)) = removed else { return };
    wcx.later(file_ops::at, move |t, wcx| {
        t.record_undo(UndoEntry::SavedSearch { before: Some(Box::new(search)), after: None, index }, wcx)
    });
    wcx.cx.refresh_windows();
    let undo = crate::commands::keymap::shortcut_label(Cmd::Undo, wcx.cx)
        .unwrap_or_else(|| Command::get(Cmd::Undo).text().into());
    wcx.request(WindowRequest::Message(filemar_i18n::tf!("saved_search.deleted", name, undo), false));
}

/// The name of the saved search the active tab shows, while it exists.
fn shown_name(read: WinRead<'_>, cx: &App) -> Option<String> {
    let id = shown_id(read)?;
    search::saved_by_id(&SettingsStore::read(cx).search.saved_searches, id).map(|s| s.name.clone())
}

/// The saved search the active tab shows.
fn shown_id(read: WinRead<'_>) -> Option<SavedSearchId> {
    match read.tabs().strip().active_tab().place() {
        Place::SavedSearch(id) => Some(*id),
        _ => None,
    }
}

/// Undo or redo of a saved search step: `after` leaves the list, `before` comes back where it stood.
pub(super) fn put_back(before: Option<&SavedSearch>, after: Option<&SavedSearch>, index: usize, cx: &mut App) {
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

/// A new search from what the active tab shows: its folder (a saved search's view: a copy of that search), its
/// search text and quick filters, hidden items as shown.
fn draft(list: Option<Entity<FileList>>, cx: &App) -> SavedSearch {
    let home = || std::env::home_dir().map(|h| h.to_string_lossy().into_owned()).unwrap_or_default();
    let mut draft = SavedSearch { hidden: SettingsStore::read(cx).list.show_hidden, ..SavedSearch::default() };
    let Some(list) = list else {
        draft.folder = home();
        return draft;
    };
    let l = list.read(cx);
    if let Some(shown) = l.shown_saved_search() {
        return SavedSearch { id: SavedSearchId::new(), name: String::new(), ..shown.clone() };
    }
    let folder = l.folder();
    let real = l.place().is_some_and(filemar_fs::path::Place::items_local);
    draft.folder = if real { folder.to_string_lossy().into_owned() } else { home() };
    let find = l.find();
    let text = find.text().trim().to_owned();
    match l.search_scope() {
        Some(crate::list::Scope::Contents) => {
            draft.content = text;
            draft.subfolders = find.recursive();
        }
        Some(_) => draft.name_pattern = text,
        // A filter of this folder alone.
        None if !text.is_empty() => {
            draft.name_pattern = text;
            draft.subfolders = false;
        }
        None => {}
    }
    let quick = find.quick();
    draft.kind = quick.kind;
    draft.extensions = quick.extension.as_ref().map(ToString::to_string).unwrap_or_default();
    let size = |value, unit| Some(SizeLimit { value, unit });
    draft.min_size = match quick.min_size {
        MinSize::Any => None,
        MinSize::OneMb => size(1, SizeUnit::Mb),
        MinSize::HundredMb => size(100, SizeUnit::Mb),
        MinSize::OneGb => size(1, SizeUnit::Gb),
    };
    let within = |count, unit| Modified::Within { count, unit };
    draft.modified = match quick.age {
        Age::Any => Modified::Any,
        Age::Today => within(1, Period::Days),
        Age::ThisWeek => within(7, Period::Days),
        Age::ThisMonth => within(1, Period::Months),
        Age::ThisYear => within(1, Period::Years),
    };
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
            let (entity, place) = (entity.clone(), Place::SavedSearch(s.id));
            MenuEntry::item(s.name.clone(), move |window, cx| {
                entity
                    .update(cx, |root, cx| root.with_part(workspace::at, window, cx, |w, wcx| w.go(place.clone(), wcx)))
            })
            .checked(shown == Some(s.id))
        })
        .collect();
    vec![MenuEntry::Separator, MenuEntry::submenu(t("common.saved_searches"), entries)]
}

/// The menu of a saved search's row: show it (here or in a new tab), rename it in place, edit, move (`moves`),
/// delete.
pub(super) fn row_menu(row: &Row, moves: Vec<MenuEntry>, cx: &mut Context<Root>) -> Vec<MenuEntry> {
    let name = row.name.to_string();
    let entity = cx.entity();
    let run = |f: fn(&mut Root, &str, &mut Window, &mut Context<Root>)| {
        let (entity, name) = (entity.clone(), name.clone());
        move |window: &mut Window, cx: &mut App| entity.update(cx, |root, cx| f(root, &name, window, cx))
    };
    // The row keeps its place as a path: read here, once.
    let Some(place) = crate::archive::place_of(&row.path) else { return Vec::new() };
    let (here, tab) = (place.clone(), place);
    let (go, new_tab, rename) = (entity.clone(), entity.clone(), entity.clone());
    let renamed = row.clone();
    let mut entries = vec![
        MenuEntry::item(Command::get(Cmd::Open).text(), move |window, cx| {
            go.update(cx, |root, cx| root.with_part(workspace::at, window, cx, |w, wcx| w.go(here.clone(), wcx)));
        }),
        MenuEntry::item(Command::get(Cmd::OpenInNewTab).text(), move |window, cx| {
            new_tab.update(cx, |root, cx| {
                root.with_part(workspace::at, window, cx, |w, wcx| w.open_in_new_tab(tab.clone(), wcx))
            });
        }),
        MenuEntry::Separator,
        MenuEntry::item(Command::get(Cmd::Rename).text(), move |window, cx| {
            rename.update(cx, |root, cx| {
                root.with_part(nav_pane::at, window, cx, |p, wcx| p.start_rename(&renamed, wcx))
            });
        })
        .shortcut(crate::commands::keymap::shortcut_label(Cmd::Rename, cx)),
        MenuEntry::item(
            Command::get(Cmd::EditSavedSearch).text(),
            run(|root, name, window, cx| {
                root.with_part(item_actions::at, window, cx, |_, wcx| edit_search(name, wcx));
            }),
        ),
    ];
    entries.extend(moves);
    entries.push(MenuEntry::Separator);
    entries.push(
        MenuEntry::item(
            Command::get(Cmd::DeleteSavedSearch).text(),
            run(|root, name, window, cx| {
                root.with_part(item_actions::at, window, cx, |_, wcx| delete_search(name, wcx));
            }),
        )
        .shortcut(crate::commands::keymap::shortcut_label(Cmd::Delete, cx)),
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
    fn edit(&self, name: Option<String>, window: &mut Window, cx: &mut App) {
        let _ = self.0.update(cx, |root, cx| {
            let (search, mode) = match &name {
                Some(name) => (
                    search::saved_by_name(&SettingsStore::read(cx).search.saved_searches, name).cloned(),
                    DialogMode::Edit,
                ),
                None => (Some(draft(root.win_read().active_list(), cx)), DialogMode::New),
            };
            let Some(search) = search else { return };
            root.ask(WindowRequest::CloseDialog, window, cx);
            root.with_part(item_actions::at, window, cx, |_, wcx| search_dialog(search, mode, ReturnTo::Settings, wcx));
        });
    }
}
