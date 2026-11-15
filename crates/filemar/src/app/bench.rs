//! What the self-test ([`crate::bench`]) does with a window: open folders in tabs, run commands, look at the
//! active list's state, reach the open dialog.

use super::Root;
use crate::commands::Cmd;
use crate::dialogs::batch_rename::BatchRename;
use crate::dialogs::tab_sessions::SessionAction;
use crate::list::Scope;
use crate::sidebar::SideAction;
use crate::widgets::menu::PopupMenu;

/// The menu bar for the self-test: shown, the title with the keyboard, the open menu (title and menu).
pub type BarState = (bool, Option<&'static str>, Option<(&'static str, Entity<PopupMenu>)>);
use gpui::{App, Context, Entity, Window};
use std::path::PathBuf;

impl Root {
    /// Opens `folder` in a new tab at the end and activates it.
    pub fn bench_open_tab(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let end = self.tabs.tabs.len();
        let index = self.tabs.open(folder, Some(end), None, true);
        self.activate_tab(index, window, cx);
    }

    /// After the self-test changed `tabs` directly: the active tab gets its list, the window publishes its tabs.
    pub fn bench_sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tabs.changed = true;
        self.activate_tab(self.tabs.active, window, cx);
    }

    /// Whether a press in the title bar armed a window move (the next mouse move starts it); `disarm` clears it.
    pub fn bench_title_move(&mut self, disarm: bool) -> bool {
        let armed = self.chrome.title_move;
        if disarm {
            self.chrome.title_move = false;
        }
        armed
    }

    /// The width the status bar was last laid out with (0 before it was shown).
    pub fn bench_status_width(&self) -> f32 {
        self.chrome.status_width.get()
    }

    pub fn bench_run(&mut self, cmd: Cmd, window: &mut Window, cx: &mut Context<Self>) {
        self.run_command(cmd, window, cx);
    }

    /// Shown items of the active list and whether it is still loading (`None`: no list yet).
    pub fn bench_list_state(&self, cx: &App) -> Option<(usize, bool)> {
        self.active_list().map(|l| {
            let l = l.read(cx);
            (l.shown_count(), l.is_loading())
        })
    }

    /// Types `text` into the active list's filter ("This folder").
    pub fn bench_filter(&mut self, text: &str, cx: &mut Context<Self>) {
        if let Some(list) = self.active_list() {
            list.update(cx, |l, cx| l.set_find_text(text, cx));
        }
    }

    /// Searches the subfolders of the active list's folder for `text`, at once.
    pub fn bench_search(&mut self, text: &str, cx: &mut Context<Self>) {
        if let Some(list) = self.active_list() {
            list.update(cx, |l, cx| {
                l.focus_find(Scope::Subfolders, cx);
                l.set_find_text(text, cx);
                l.submit_find(cx);
            });
        }
    }

    /// Back to the plain folder after [`Self::bench_search`].
    pub fn bench_clear_find(&mut self, cx: &mut Context<Self>) {
        if let Some(list) = self.active_list() {
            list.update(cx, |l, cx| {
                l.clear_find(cx);
                l.set_find_scope(Scope::Folder, cx);
            });
        }
    }

    /// The status bar message: the window's (file operations, archives, renames) or else the active list's.
    pub fn bench_message(&self, cx: &App) -> Option<String> {
        let own = self.fops.message.as_ref().map(|(text, _)| text.clone());
        own.or_else(|| self.active_list().and_then(|l| l.read(cx).bench_messages().0))
    }

    pub fn bench_search_running(&self, cx: &App) -> bool {
        self.active_list().is_some_and(|l| l.read(cx).is_search_running())
    }

    pub fn bench_open_settings(&mut self, page: crate::prefs::Page, window: &mut Window, cx: &mut Context<Self>) {
        self.open_settings(page, window, cx);
    }

    pub fn bench_close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_dialog(window, cx);
    }

    /// The batch rename dialog, while it is open.
    pub fn bench_rename_dialog(&self) -> Option<Entity<BatchRename>> {
        self.bench_dialog()?.downcast::<BatchRename>().ok()
    }

    /// The open dialog, if it is a `V`.
    pub fn bench_dialog_as<V: 'static>(&self) -> Option<Entity<V>> {
        self.bench_dialog()?.downcast::<V>().ok()
    }

    /// The menu bar: shown, the title that has the keyboard, the open menu (title and menu).
    pub fn bench_menu_bar(&self) -> BarState {
        let bar = &self.menu_bar;
        (bar.open, bar.keyboard.map(|m| m.label()), bar.menu.as_ref().map(|(m, e, _)| (m.label(), e.clone())))
    }

    /// The open popup menu (context menu, lists), if any.
    pub fn bench_popup(&self) -> Option<Entity<PopupMenu>> {
        self.menu.as_ref().map(|(menu, _, _)| menu.clone())
    }

    /// Shows the tab bar's "Close … tabs?" for no tabs (a modal overlay; answering it closes nothing).
    pub fn bench_show_close_question(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.chrome.overlay = Some(super::chrome::Overlay::ConfirmClose(Vec::new(), None));
        window.focus(&self.chrome.overlay_focus, cx);
        cx.notify();
    }

    /// Whether one of the tab bar's overlays is open.
    pub fn bench_overlay_open(&self) -> bool {
        self.chrome.overlay.is_some()
    }

    /// Whether a question (`dialogs::confirm`) is open.
    pub fn bench_confirm_open(&self) -> bool {
        self.bench_dialog().is_some_and(|d| d.downcast::<crate::dialogs::confirm::Confirm>().is_ok())
    }

    /// Carries out a tab sessions dialog action (save, open, update, delete).
    pub fn bench_tab_session(&mut self, action: SessionAction, window: &mut Window, cx: &mut Context<Self>) {
        self.tab_session_action(action, window, cx);
        cx.notify();
    }

    /// Opens a location like a click in the navigation pane.
    pub fn bench_go_location(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.side_action(SideAction::Go(path), window, cx);
    }

    /// The number of tabs and whether the active one shows a file in a tab of its own.
    pub fn bench_file_tab(&self) -> (usize, bool) {
        (self.tabs.tabs.len(), self.tabs.active_tab().is_file())
    }

    /// The text the active file tab shows and whether the user may edit it; `None` while it shows none.
    pub fn bench_file_text(&self, cx: &App) -> Option<(String, bool)> {
        self.active_file()?.read(cx).bench_text(cx)
    }

    /// Expands or collapses the row of a plugin's node in the navigation pane.
    pub fn bench_expand_node(&mut self, node: &std::path::Path, open: bool, cx: &mut Context<Self>) {
        self.expand_side_row(crate::sidebar::Section::Plugins, node, true, open, cx);
        cx.notify();
    }

    /// The rows of plugins in the navigation pane: their names and levels.
    pub fn bench_plugin_rows(&self) -> Vec<(String, u8)> {
        let rows = self.chrome.sidebar.visible_rows().filter(|r| r.plugin.is_some());
        rows.map(|r| (r.name.to_string(), r.indent)).collect()
    }

    /// Types `text` into the open address bar (as one paste).
    pub fn bench_address_text(&mut self, text: &str, cx: &mut Context<Self>) {
        if let Some(edit) = self.chrome.nav.edit.as_ref() {
            edit.input.update(cx, |input, cx| input.set_text(text, cx));
        }
    }

    /// Opens shell `shell` (id) below the list or as a shell tab, like the Shell menu.
    pub fn bench_open_shell(&mut self, shell: &str, as_tab: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.open_shell(Some(shell), as_tab, window, cx);
        cx.notify();
    }

    /// What is open over the list: a popup menu, the menu bar (or one of its menus), the command palette.
    pub fn bench_popups(&self) -> (bool, bool, bool) {
        let bar = self.menu_bar.open || self.menu_bar.menu.is_some();
        (self.menu.is_some(), bar, self.palette.is_some())
    }
}

/// Menu entries as the self-test compares them: labels, submenus as `Label[…]`, separators as `-`.
pub fn bench_shape(entries: &[crate::widgets::menu::MenuEntry]) -> Vec<String> {
    use crate::widgets::menu::MenuEntry;
    entries
        .iter()
        .map(|e| match e {
            MenuEntry::Item { label, .. } => label.to_string(),
            MenuEntry::Submenu { label, entries } => format!("{label}[{}]", bench_shape(entries).join(",")),
            MenuEntry::Separator => "-".into(),
        })
        .collect()
}

impl Root {
    /// The open popup menu as [`bench_shape`] shows it; empty: none is open.
    pub fn bench_open_menu(&self, cx: &gpui::App) -> Vec<String> {
        self.menu.as_ref().map(|(menu, _, _)| bench_shape(menu.read(cx).bench_entries())).unwrap_or_default()
    }

    /// The list's context menu as [`bench_shape`] shows it.
    pub fn bench_list_menu(&self, window: &Window, cx: &mut Context<Self>) -> Vec<String> {
        bench_shape(&self.list_menu_entries(window, cx))
    }

    /// Menu `menu` of the menu bar as [`bench_shape`] shows it.
    pub fn bench_bar_menu(&self, menu: crate::commands::Menu, window: &Window, cx: &mut Context<Self>) -> Vec<String> {
        bench_shape(&self.menu_entries(menu, window, cx))
    }

    /// The plugins' buttons of the command bar here: `plugin/id`.
    pub fn bench_plugin_buttons(&self, cx: &App) -> Vec<String> {
        let ui = &crate::shared::Shared::get(cx).plugins.ui;
        self.command_bar_buttons(ui, cx).iter().map(|b| format!("{}/{}", b.plugin, b.id)).collect()
    }

    /// The drop-down of `plugin`'s menu `menu` as [`bench_shape`] shows it.
    pub fn bench_dropdown(&self, plugin: &str, menu: &str, cx: &mut Context<Self>) -> Vec<String> {
        bench_shape(&super::plugin_glue::dropdown_entries(&cx.weak_entity(), plugin, menu, cx))
    }

    /// The plugins' status bar items here: `plugin/id`.
    pub fn bench_status_items(&self, cx: &App) -> Vec<String> {
        let ui = &crate::shared::Shared::get(cx).plugins.ui;
        self.status_items_here(ui, cx).iter().map(|s| format!("{}/{}", s.plugin, s.id)).collect()
    }
}
