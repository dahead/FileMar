//! Saved searches in the window: the commands (new, edit, delete), the dialog, storing them with undo (Ctrl+Z
//! brings a deleted or changed search back), the "Saved searches" submenu of the Go menu and the menu of a saved
//! search's row in the navigation pane. A new search is filled in from what the tab shows: its folder, its search
//! text and its quick filters.

use super::Root;
use super::dialog::Kind;
use crate::commands::{Cmd, Command};
use crate::dialogs::saved_search::{SavedSearchDialog, SavedSearchEvent};
use crate::prefs::saved_searches::SavedSearchHost;
use crate::shared::Shared;
use crate::sidebar::Row;
use crate::widgets::menu::MenuEntry;
use filemar_core::i18n::t;
use filemar_core::listing::filter::{Age, MinSize};
use filemar_core::saved_search::{self, Modified, Period, SavedSearch, SizeLimit, SizeUnit};
use filemar_core::undo::UndoEntry;
use filemar_core::virtual_folder;
use gpui::{App, AppContext as _, BorrowAppContext as _, Context, WeakEntity, Window};
use std::rc::Rc;

impl Root {
    /// A saved search was renamed (here, in another window or by undo): tabs not shown yet open it under its new
    /// name, and Back / Forward follow it (shown views follow on their own). Runs every frame: compares a version.
    pub(super) fn follow_saved_renames(&mut self, cx: &Context<Self>) {
        let shared = Shared::get(cx);
        if self.chrome.searches_seen.0 == shared.settings_version {
            return;
        }
        let now: Vec<(String, String)> =
            shared.settings.saved_searches.iter().map(|s| (s.id.clone(), s.name.clone())).collect();
        let case = shared.platform.path_case();
        let old = std::mem::replace(&mut self.chrome.searches_seen, (shared.settings_version, now)).1;
        let seen = &self.chrome.searches_seen.1;
        let renamed = old.iter().filter_map(|(id, name)| {
            let (_, new) = seen.iter().find(|(i, n)| i == id && n != name)?;
            Some((virtual_folder::search_path(name), virtual_folder::search_path(new)))
        });
        for (from, to) in renamed {
            for tab in &mut self.tabs.tabs {
                tab.history.moved(&from, &to, case);
                if tab.list.is_none() && tab.path() == from {
                    tab.set_path(to.clone());
                    self.tabs.changed = true;
                }
            }
        }
    }

    pub(super) fn saved_search_command_enabled(&self, cmd: Cmd, cx: &App) -> Option<bool> {
        match cmd {
            Cmd::NewSavedSearch => Some(true),
            Cmd::EditSavedSearch | Cmd::DeleteSavedSearch => Some(self.shown_saved_search_name(cx).is_some()),
            _ => None,
        }
    }

    pub(super) fn run_saved_search_command(&mut self, cmd: Cmd, window: &mut Window, cx: &mut Context<Self>) {
        match cmd {
            Cmd::NewSavedSearch => {
                let draft = self.saved_search_draft(cx);
                self.open_saved_search_dialog(draft, false, false, window, cx);
            }
            Cmd::EditSavedSearch => {
                if let Some(name) = self.shown_saved_search_name(cx) {
                    self.edit_saved_search(&name, window, cx);
                }
            }
            Cmd::DeleteSavedSearch => {
                if let Some(name) = self.shown_saved_search_name(cx) {
                    self.delete_saved_search(&name, cx);
                }
            }
            _ => {}
        }
    }

    /// The name of the saved search the active tab shows, while it exists.
    fn shown_saved_search_name(&self, cx: &App) -> Option<String> {
        let name = virtual_folder::search_name(self.tabs.active_tab().path())?;
        saved_search::by_name(&Shared::get(cx).settings.saved_searches, name).map(|s| s.name.clone())
    }

    pub(super) fn edit_saved_search(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(search) = saved_search::by_name(&Shared::get(cx).settings.saved_searches, name).cloned() else {
            return;
        };
        self.open_saved_search_dialog(search, true, false, window, cx);
    }

    /// The dialog for `search` (`editing`: a stored one); `from_settings`: the settings' list of saved searches
    /// opened it, and it shows again when the dialog closes.
    fn open_saved_search_dialog(
        &mut self,
        search: SavedSearch,
        editing: bool,
        from_settings: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dialog = cx.new(|cx| SavedSearchDialog::new(search, editing, window, cx));
        self.show_dialog(
            dialog,
            Kind::Other,
            false,
            |_| Some(SavedSearchEvent::Cancel),
            move |root, e: &SavedSearchEvent, window, cx| {
                root.close_dialog(window, cx);
                if let SavedSearchEvent::Save(search) = e {
                    root.store_saved_search((**search).clone(), editing, cx);
                }
                if from_settings {
                    let section = Some(crate::prefs::SAVED_SEARCHES_SECTION);
                    root.open_settings_at(crate::prefs::Page::Navigation, section, window, cx);
                }
            },
            window,
            cx,
        );
    }

    /// Stores a new or edited search (undoable); a new one is shown in the active tab, the views of an edited one
    /// follow by themselves.
    pub(super) fn store_saved_search(&mut self, search: SavedSearch, editing: bool, cx: &mut Context<Self>) {
        let path = virtual_folder::search_path(&search.name);
        let (mut before, mut index) = (None, 0);
        cx.update_global::<Shared, _>(|s, _| {
            let list = &mut s.settings.saved_searches;
            before = saved_search::by_id(list, &search.id).cloned().map(Box::new);
            index = saved_search::upsert(list, search.clone());
            s.save_settings();
        });
        self.record_undo(UndoEntry::SavedSearch { before, after: Some(Box::new(search)), index }, cx);
        cx.refresh_windows();
        if !editing {
            self.go(path, cx);
        }
    }

    /// Deletes the saved search `name` (undoable, the status bar says how).
    pub(super) fn delete_saved_search(&mut self, name: &str, cx: &mut Context<Self>) {
        let mut removed = None;
        cx.update_global::<Shared, _>(|s, _| {
            let list = &mut s.settings.saved_searches;
            if let Some(i) = list.iter().position(|x| x.name == name) {
                removed = Some((i, list.remove(i)));
                s.save_settings();
            }
        });
        let Some((index, search)) = removed else { return };
        self.record_undo(UndoEntry::SavedSearch { before: Some(Box::new(search)), after: None, index }, cx);
        cx.refresh_windows();
        let undo = Command::get(Cmd::Undo).shortcut_label().unwrap_or_else(|| Command::get(Cmd::Undo).text().into());
        self.show_message(filemar_core::tf!("saved_search.deleted", name, undo), false, cx);
    }

    /// Undo or redo of a saved search step: `after` leaves the list, `before` comes back where it stood.
    pub(super) fn put_back_saved_search(
        &mut self,
        before: Option<&SavedSearch>,
        after: Option<&SavedSearch>,
        index: usize,
        cx: &mut Context<Self>,
    ) {
        cx.update_global::<Shared, _>(|s, _| {
            let list = &mut s.settings.saved_searches;
            let at = after.and_then(|a| list.iter().position(|x| x.id == a.id));
            if let Some(i) = at {
                list.remove(i);
            }
            if let Some(b) = before.filter(|b| saved_search::by_id(list, &b.id).is_none()) {
                list.insert(at.unwrap_or(index).min(list.len()), b.clone());
            }
            s.save_settings();
        });
        cx.refresh_windows();
    }

    /// A new search from what the active tab shows: its folder (a saved search's view: a copy of that search), its
    /// search text and quick filters, hidden items as shown.
    fn saved_search_draft(&self, cx: &App) -> SavedSearch {
        let home = || std::env::home_dir().map(|h| h.to_string_lossy().into_owned()).unwrap_or_default();
        let mut draft = SavedSearch { hidden: Shared::get(cx).settings.show_hidden, ..SavedSearch::default() };
        let Some(list) = self.active_list() else {
            draft.folder = home();
            return draft;
        };
        let l = list.read(cx);
        if let Some(shown) = l.shown_saved_search() {
            return SavedSearch { id: String::new(), name: String::new(), ..shown.clone() };
        }
        let folder = l.folder();
        let real = !virtual_folder::is_virtual(folder)
            && !filemar_core::remote::is_remote(folder)
            && !crate::archive::in_archive(folder);
        draft.folder = if real { folder.to_string_lossy().into_owned() } else { home() };
        let find = l.find();
        let text = find.text.trim().to_owned();
        match l.search_scope() {
            Some(crate::list::Scope::Contents) => {
                draft.content = text;
                draft.subfolders = find.recursive;
            }
            Some(_) => draft.name_pattern = text,
            // A filter of this folder alone.
            None if !text.is_empty() => {
                draft.name_pattern = text;
                draft.subfolders = false;
            }
            None => {}
        }
        let quick = &find.quick;
        draft.kind = quick.kind;
        draft.extensions = quick.extension.clone().unwrap_or_default();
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
    pub(super) fn saved_search_menu(&self, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let list = &Shared::get(cx).settings.saved_searches;
        if list.is_empty() {
            return Vec::new();
        }
        let shown = virtual_folder::search_name(self.tabs.active_tab().path()).map(str::to_owned);
        let entity = cx.entity();
        let entries = list
            .iter()
            .map(|s| {
                let (entity, path) = (entity.clone(), virtual_folder::search_path(&s.name));
                MenuEntry::item(s.name.clone(), move |_, cx| entity.update(cx, |root, cx| root.go(path.clone(), cx)))
                    .checked(shown.as_deref() == Some(s.name.as_str()))
            })
            .collect();
        vec![MenuEntry::Separator, MenuEntry::submenu(t("common.saved_searches"), entries)]
    }

    /// The menu of a saved search's row: show it (here or in a new tab), rename it in place, edit, move, delete.
    pub(super) fn saved_search_row_menu(&self, row: &Row, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let name = row.name.to_string();
        let entity = cx.entity();
        let run = |f: fn(&mut Root, &str, &mut Window, &mut Context<Root>)| {
            let (entity, name) = (entity.clone(), name.clone());
            move |window: &mut Window, cx: &mut App| entity.update(cx, |root, cx| f(root, &name, window, cx))
        };
        let path = row.path.clone();
        let (here, tab) = (path.clone(), path);
        let (go, new_tab, rename) = (entity.clone(), entity.clone(), entity.clone());
        let renamed = row.clone();
        let mut entries = vec![
            MenuEntry::item(Command::get(Cmd::Open).text(), move |_, cx| {
                go.update(cx, |root, cx| root.go(here.clone(), cx));
            }),
            MenuEntry::item(Command::get(Cmd::OpenInNewTab).text(), move |_, cx| {
                new_tab.update(cx, |root, cx| root.open_in_new_tab(tab.clone(), cx));
            }),
            MenuEntry::Separator,
            MenuEntry::item(Command::get(Cmd::Rename).text(), move |window, cx| {
                rename.update(cx, |root, cx| root.start_side_rename(&renamed, window, cx));
            })
            .shortcut(Command::get(Cmd::Rename).shortcut_label()),
            MenuEntry::item(
                Command::get(Cmd::EditSavedSearch).text(),
                run(|root, name, window, cx| {
                    root.edit_saved_search(name, window, cx);
                }),
            ),
        ];
        entries.extend(self.move_row_entries(row, cx));
        entries.push(MenuEntry::Separator);
        entries.push(
            MenuEntry::item(
                Command::get(Cmd::DeleteSavedSearch).text(),
                run(|root, name, _, cx| {
                    root.delete_saved_search(name, cx);
                }),
            )
            .shortcut(Command::get(Cmd::Delete).shortcut_label()),
        );
        entries
    }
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
            let search = match &name {
                Some(name) => saved_search::by_name(&Shared::get(cx).settings.saved_searches, name).cloned(),
                None => Some(root.saved_search_draft(cx)),
            };
            let Some(search) = search else { return };
            root.close_dialog(window, cx);
            root.open_saved_search_dialog(search, name.is_some(), true, window, cx);
        });
    }
}
