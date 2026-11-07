//! What the self-test ([`crate::bench`]) does with a window: open folders in tabs, run commands, look at the active
//! list's state.

use super::{App, Shared};
use crate::commands::Cmd;
use std::path::PathBuf;

impl App {
    /// Opens `folder` in a new tab at the end and activates it.
    pub fn bench_open_tab(&mut self, folder: PathBuf) {
        self.open_folder_tab(folder);
    }

    pub fn bench_run(&mut self, ctx: &egui::Context, cmd: Cmd, shared: &mut Shared) {
        self.run_command(ctx, cmd, shared);
    }

    /// The window's tabs (functional self-tests look at and change them directly).
    pub fn bench_tabs(&self) -> &crate::tabs::Tabs {
        &self.tabs
    }

    pub fn bench_tabs_mut(&mut self) -> &mut crate::tabs::Tabs {
        &mut self.tabs
    }

    /// Opens the settings window on `page`.
    pub fn bench_open_settings(&mut self, ctx: &egui::Context, page: crate::prefs::Page, shared: &Shared) {
        self.open_settings(ctx, page, shared);
    }

    /// The batch rename dialog, while it is open.
    pub fn bench_rename_dialog(&mut self) -> Option<&mut crate::dialogs::batch_rename::BatchRename> {
        match self.dialog.as_mut() {
            Some(crate::dialogs::Dialog::Rename(dialog)) => Some(dialog),
            _ => None,
        }
    }

    /// Carries out a tab sessions dialog action (save, open, update, delete).
    pub fn bench_tab_session(&mut self, action: crate::dialogs::tab_sessions::SessionAction, shared: &mut Shared) {
        self.tab_session_action(action, shared);
    }

    /// Opens a location like a click in the sidebar.
    pub fn bench_go_location(&mut self, path: PathBuf, shared: &Shared) {
        self.go_location(path, shared);
    }

    /// Opens shell `shell` (id) below the list or as a shell tab, like the Shell menu.
    pub fn bench_open_shell(&mut self, ctx: &egui::Context, shell: &str, as_tab: bool, shared: &Shared) {
        self.open_shell(ctx, Some(shell), as_tab, shared);
    }

    pub fn bench_renderer(&self) -> String {
        self.renderer.as_ref().map(|r| r.name.clone()).unwrap_or_default()
    }

    /// Shown items of the active list and whether it is still loading (`None`: no list yet).
    pub fn bench_list_state(&self) -> Option<(usize, bool)> {
        self.tabs.active_list().map(|l| (l.shown_count(), l.is_loading()))
    }

    /// Types `text` into the active list's filter ("This folder").
    pub fn bench_filter(&mut self, text: &str, now: f64, shared: &Shared) {
        if let Some(list) = self.tabs.active_list_mut() {
            list.set_find_text(text, now, &shared.settings);
        }
    }

    /// Closes the open dialog (settings window).
    pub fn bench_close_dialog(&mut self) {
        self.dialog = None;
    }

    /// Searches the subfolders of the active list's folder for `text`, at once.
    pub fn bench_search(&mut self, text: &str, shared: &Shared) {
        if let Some(list) = self.tabs.active_list_mut() {
            list.focus_find(crate::list::Scope::Subfolders, &shared.settings);
            list.set_find_text(text, 0.0, &shared.settings);
            list.submit_find(&shared.settings);
        }
    }

    pub fn bench_search_running(&self) -> bool {
        self.tabs.active_list().is_some_and(|l| l.is_search_running())
    }
}
