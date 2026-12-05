//! The window's side of the file list: the lists' events, routed to the tab (`Workspace::list_event`) and the parts
//! that handle them (column menu, new tabs, recent files, …), each through `with_part` or a request. The commands
//! that act on the active tab's list are `ActiveList`'s.

use super::Root;
use super::active_list;
use super::command_state::CommandStates;
use super::context_menu::ItemMenu;
use super::dialog::Ask;
use super::file_ops;
use super::item_actions;
use super::menus;
use super::part::{MenuRequest, WindowRequest};
use super::search_ui;
use super::workspace;
use crate::app_state::session_store::SessionStore;
use crate::commands::Cmd;
use crate::list::{ListEvent, ListPane};
use crate::tabs::TabId;
use gpui::{AppContext as _, Context, Window};

impl Root {
    /// Routes an event of tab `tab_id`'s list: the tab keeps its history, path and look; the rest goes to the part
    /// that handles it (menus, new tabs, recent files, file operations, dialogs).
    pub(super) fn list_event(&mut self, tab_id: TabId, event: &ListEvent, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(event, ListEvent::AltUsed) {
            return self.with_part(menus::at, window, cx, |m, _| m.bar_mut().alt_used());
        }
        // Only a tab with a list sends its events.
        let (Some(list), Some(pane)) = (self.workspace.list_of(tab_id), self.workspace.pane_of(tab_id)) else { return };
        match event {
            ListEvent::Navigated { .. } | ListEvent::Shown(_) | ListEvent::LookChanged => {
                self.with_part(workspace::at, window, cx, |w, wcx| w.list_event(tab_id, event, wcx));
            }
            ListEvent::ContextMenu(at) => {
                // Shift+right click on items opens the system's menu where there is one.
                let kind = if window.modifiers().shift { ItemMenu::System } else { ItemMenu::Own };
                let request = WindowRequest::Menu(MenuRequest::List(*at, kind));
                self.ask(request, window, cx);
            }
            ListEvent::ColumnMenu(at) => {
                let mut entries = ListPane::column_menu_entries(&pane, cx);
                entries.push(crate::widgets::menu::MenuEntry::Separator);
                entries.push(CommandStates::of(self, window, cx).entry(Cmd::SizeColumnsToFit, cx));
                self.ask(WindowRequest::Menu(MenuRequest::Entries(entries, *at, None)), window, cx);
            }
            ListEvent::SearchInNewTab { scope, recursive, query } => {
                let Some(folder) = self.workspace.tabs.strip().tabs().iter().find(|t| t.id() == tab_id) else { return };
                let folder = folder.place().clone();
                let (scope, recursive) = (*scope, *recursive);
                self.with_part(workspace::at, window, cx, |w, wcx| {
                    w.search_in_new_tab(folder, scope, recursive, query, wcx)
                });
                // Typing goes on in the search box, now for the new tab.
                self.with_part(search_ui::at, window, cx, |s, wcx| s.focus_search_box(wcx.window, wcx.cx));
            }
            // The list hands out paths: the place is read here, once.
            ListEvent::OpenInNewTab(path) => {
                let look = list.read(cx).own_look();
                if let Some(place) = crate::archive::place_of(path) {
                    self.with_part(workspace::at, window, cx, |w, _| w.open_behind(place, look));
                }
            }
            ListEvent::Opened(files) => {
                SessionStore::change(cx, |s| {
                    let case = filemar_platform::current().path_case();
                    for file in files.iter().filter_map(|f| crate::archive::item_path(f)) {
                        s.recent_files.visit(file, case);
                    }
                });
            }
            ListEvent::Undo(entry) => {
                self.with_part(file_ops::at, window, cx, |t, wcx| t.record_undo(entry.clone(), wcx))
            }
            ListEvent::Transfer { kind, paths, read_only, target } => {
                let (kind, paths, read_only, target) = (*kind, paths.clone(), *read_only, target.clone());
                self.with_part(file_ops::at, window, cx, |t, wcx| {
                    t.transfer_paths_to(kind, paths, read_only, target, wcx)
                });
            }
            ListEvent::Trash { paths, ask } => {
                let (paths, ask) = (paths.clone(), *ask);
                self.with_part(file_ops::at, window, cx, |_, wcx| super::delete::trash_thrown(paths, ask, wcx));
            }
            // "Open 42 files?": the first button opens them.
            ListEvent::ConfirmOpen(n) => {
                let n = *n;
                let confirm = cx.new(|cx| crate::dialogs::confirm::Confirm::open_files(n, cx));
                let ask = Ask::confirm(confirm, active_list::at, move |_, chosen, wcx| {
                    if chosen == 0 {
                        pane.update(wcx.cx, |p, cx| p.open_selected_confirmed(cx));
                    }
                });
                self.ask(WindowRequest::Dialog(ask), window, cx);
            }
            // Only for the list in front, and not over another dialog (several restored tabs on one server).
            ListEvent::NeedsLogin(folder)
                if !self.dialogs.is_open() && self.workspace.active_list().as_ref() == Some(&list) =>
            {
                let address = folder.to_string_lossy().into_owned();
                let server = Some((address, String::new()));
                self.with_part(item_actions::at, window, cx, |i, wcx| i.connect_server(server, wcx));
            }
            ListEvent::NeedsLogin(_) => {}
            ListEvent::RemoteEdited { local, remote } => {
                let (local, remote) = (local.clone(), remote.clone());
                self.with_part(file_ops::at, window, cx, |_, wcx| super::remote_edit::ask(local, remote, wcx));
            }
            // Taken above.
            ListEvent::AltUsed => {}
        }
        cx.notify();
    }
}
