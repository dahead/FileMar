//! Navigation of the active tab (back, forward, up, go to a folder), the navigation bar and pane, and the work after
//! each frame: recording navigations in the tab history, requests from the lists and the tab bar, the folder
//! watcher and the window title.

use super::{App, Request, Shared, TabBundle};
use crate::nav::{NavAction, NavEnv};
use crate::sidebar::{SideAction, SideEnv};
use crate::tabs::bar::BarAction;
use crate::theme::{self, metrics as m};
use filemar_core::history::FolderList;
use filemar_core::session::TabState;
use std::path::PathBuf;

impl App {
    /// Opens a sidebar location; one the network monitor knows to be unreachable shows a message instead of
    /// waiting for it.
    pub(super) fn go_location(&mut self, path: PathBuf, shared: &Shared) {
        if shared.network.unreachable(&path) {
            let name = path.to_string_lossy().into_owned();
            if let Some(list) = self.list_mut() {
                list.show_message(filemar_core::tf!("{} is not reachable right now.", name), true);
            }
            shared.network.check_now();
        } else {
            self.go(path, shared);
        }
    }

    pub(super) fn go(&mut self, path: PathBuf, shared: &Shared) {
        if self.shell_tab_go(path.clone()) {
            return;
        }
        if let Some(list) = self.tabs.active_list_mut() {
            list.navigate(path, &shared.settings);
        }
    }

    pub(super) fn go_back(&mut self, shared: &Shared) {
        if self.second_nav(crate::nav::NavAction::Back, shared) {
            return;
        }
        let tab = self.tabs.active_tab_mut();
        let current = tab.path.to_string_lossy().into_owned();
        if let Some(target) = tab.history.go_back(&current) {
            tab.path = PathBuf::from(target);
            if let Some(list) = &mut tab.list {
                list.show_folder(tab.path.clone(), &shared.settings);
            }
            self.tabs.changed = true;
        }
    }

    pub(super) fn go_forward(&mut self, shared: &Shared) {
        if self.second_nav(crate::nav::NavAction::Forward, shared) {
            return;
        }
        let tab = self.tabs.active_tab_mut();
        let current = tab.path.to_string_lossy().into_owned();
        if let Some(target) = tab.history.go_forward(&current) {
            tab.path = PathBuf::from(target);
            if let Some(list) = &mut tab.list {
                list.show_folder(tab.path.clone(), &shared.settings);
            }
            self.tabs.changed = true;
        }
    }

    pub(super) fn go_up(&mut self, shared: &Shared) {
        if let Some(list) = self.list_mut() {
            list.go_up(&shared.settings);
        }
    }

    /// Opens `path` in a new tab right of the active one (in its group), in the background.
    pub(super) fn open_in_new_tab(&mut self, path: PathBuf) {
        let group = self.tabs.active_tab().group.clone();
        self.tabs.open(path, None, group, false);
    }

    pub(super) fn nav_bar(&mut self, ui: &mut egui::Ui, shared: &mut Shared) {
        let mut full = ui.max_rect();
        // With the second list shown, each list has its bar above it: this one ends where the second list begins.
        if let Some(split) = self.second_split(full) {
            let palette = theme::palette(shared.settings.theme, ui);
            self.second_nav_bar(ui, full.with_min_x(split), shared, palette);
            full = full.with_max_x(split);
        }
        let tab = self.tabs.active_tab();
        let case = shared.platform.path_case();
        let current = tab.path.to_string_lossy();
        let env = NavEnv {
            platform: shared.platform,
            palette: theme::palette(shared.settings.theme, ui),
            folder: &tab.path,
            can_back: !tab.history.back.is_empty(),
            can_forward: !tab.history.forward.is_empty(),
            can_up: filemar_core::virtual_folder::parent(&tab.path, true).is_some(),
            show_hidden: shared.settings.show_hidden,
            recent: shared.session.recent_folders.menu(&current, 15, case).collect(),
        };
        let find_width = crate::find::box_width(full.width());
        let find_rect = egui::Rect::from_center_size(
            egui::pos2(full.right() - 8.0 - find_width / 2.0, full.center().y),
            egui::vec2(find_width, m::CONTROL_HEIGHT),
        );
        // A tab without a file list (a shell tab) has no search box: the address bar takes the whole width.
        let has_list = self.tabs.active_list().is_some();
        let nav_rect =
            if has_list { full.with_max_x(find_rect.left() - 2.0) } else { full.with_max_x(full.right() - 8.0) };
        let mut nav_ui = ui.new_child(egui::UiBuilder::new().max_rect(nav_rect));
        let action = self.nav.show(&mut nav_ui, &env);
        if let Some(list) = self.tabs.active_list_mut() {
            crate::find::search_box(ui, find_rect, list, &mut self.find, &shared.settings);
        }
        let Some(action) = action else { return };
        // The tab's bar acts on the tab's list, even while the second list has the focus.
        self.second_focused = false;
        match action {
            NavAction::Back => self.go_back(shared),
            NavAction::Forward => self.go_forward(shared),
            NavAction::Up => self.go_up(shared),
            NavAction::Refresh => {
                if let Some(list) = self.tabs.active_list_mut() {
                    list.refresh();
                }
            }
            NavAction::Go(path) => self.go(path, shared),
            NavAction::GoNewTab(path) => self.open_in_new_tab(path),
        }
    }

    pub(super) fn sidebar_ui(&mut self, ui: &mut egui::Ui, shared: &mut Shared) {
        let Some(icons) = self.icons.as_mut() else { return };
        let tab = &self.tabs.tabs[self.tabs.active];
        let mut env = SideEnv {
            settings: &shared.settings,
            locations: shared.locations.get().map(Vec::as_slice),
            folder: &tab.path,
            palette: theme::palette(shared.settings.theme, ui),
            icons,
            network: shared.network.snapshot(),
        };
        let Some(action) = self.sidebar.show(ui, &mut env) else { return };
        let case = shared.platform.path_case();
        match action {
            SideAction::Go(path) => self.go_location(path, shared),
            SideAction::Reconnect(path, remote) => shared.network.connect(shared.platform, path, Some(remote)),
            SideAction::Disconnect(path) => shared.network.connect(shared.platform, path, None),
            SideAction::GoNewTab(path) => self.open_in_new_tab(path),
            SideAction::NewWindow(path) => shared.requests.push(Request::NewWindow(single_tab(path))),
            SideAction::Pin(path) => {
                shared.settings.pinned_folders.add_folder(&path.to_string_lossy(), case);
                shared.save_settings();
            }
            SideAction::Unpin(path) => {
                shared.settings.pinned_folders.remove_folder(&path.to_string_lossy(), case);
                shared.save_settings();
            }
            SideAction::RemoveFavorite(path) => {
                shared.settings.favorites.remove_folder(&path.to_string_lossy(), case);
                shared.save_settings();
            }
        }
    }

    /// Opens a file from the recent files (it moves to the top). Errors (a file that is gone) show in the list's
    /// status bar.
    pub(super) fn open_recent_file(&mut self, path: PathBuf, shared: &mut Shared) {
        shared.session.recent_files.visit(&path.to_string_lossy(), shared.platform.path_case());
        shared.session_dirty = true;
        if let Some(list) = self.list_mut() {
            list.open_files(vec![path]);
        }
    }

    /// Bookkeeping after the frame: history, requests of the lists and the tab bar, watcher, window title.
    pub(super) fn after_frame(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        let case = shared.platform.path_case();
        let mut new_tabs = Vec::new();
        let mut undo = Vec::new();
        for tab in &mut self.tabs.tabs {
            let Some(list) = &mut tab.list else { continue };
            if let Some(from) = list.take_navigation() {
                let to = list.folder().to_path_buf();
                tab.history.navigated(&from.to_string_lossy(), &to.to_string_lossy(), case);
                shared.visited(&to);
                if shared.settings.terminal_follows_folder {
                    for session in &mut tab.terms.sessions {
                        session.follow(&to);
                    }
                }
                tab.path = to;
                self.tabs.changed = true;
            }
            for request in list.take_requests() {
                match request {
                    crate::list::ListRequest::OpenInNewTab(path) => new_tabs.push(path),
                    crate::list::ListRequest::Undo(entry) => undo.push(entry),
                    crate::list::ListRequest::Opened(files) => {
                        for file in files {
                            shared.session.recent_files.visit(&file.to_string_lossy(), case);
                        }
                        shared.session_dirty = true;
                    }
                }
            }
        }
        for entry in undo {
            self.record_undo(entry, shared);
        }
        for path in new_tabs {
            self.open_in_new_tab(path);
        }
        for action in std::mem::take(&mut self.bar_actions) {
            self.bar_action(ctx, action, shared);
        }
        self.terminals_after_frame();
        if let Some(message) = shared.network.take_message()
            && let Some(list) = self.list_mut()
        {
            list.show_message(message, true);
        }
        self.compare_after_frame(shared);
        let mut changed = std::mem::take(&mut self.tabs.changed);
        if changed {
            shared.session_dirty = true;
        }
        self.watch_folders(ctx, &shared.settings);
        let title = format!("{} – {}", self.tabs.active_tab().title(), filemar_core::APP_NAME);
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
            changed = true;
        }
        self.publish_window_info(shared, changed);
    }

    pub(super) fn bar_action(&mut self, ctx: &egui::Context, action: BarAction, shared: &mut Shared) {
        match action {
            BarAction::CloseWindow => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            BarAction::FocusAddress => {
                let path = self.tabs.active_tab().path.clone();
                self.nav.begin_edit(&path);
            }
            BarAction::MoveToNewWindow { ids } => {
                let bundle = self.tabs.take_bundle(&ids);
                shared.requests.push(Request::NewWindow(bundle));
            }
            BarAction::MoveToWindow { ids, window } => {
                if ids.len() >= self.tabs.tabs.len() {
                    shared.requests.push(Request::MergeInto(window));
                } else {
                    let bundle = self.tabs.take_bundle(&ids);
                    shared.requests.push(Request::GiveTabs { bundle, window });
                }
            }
            BarAction::ConfirmClose(ids) => {
                // Another dialog (the settings window closing a group) stays open: the user chose explicitly there.
                if self.dialog.is_none() {
                    self.dialog = Some(crate::dialogs::Dialog::ConfirmCloseTabs(ids));
                } else {
                    let mut out = Vec::new();
                    crate::tabs::menu::close_now(&mut self.tabs, &ids, &mut out);
                    self.bar_actions.extend(out);
                }
            }
            BarAction::Detach { ids, pointer } => {
                let bundle = self.tabs.take_bundle(&ids);
                shared.requests.push(Request::DropTabs { bundle, pointer });
            }
            BarAction::NameGroup { group, new } => {
                // The settings window names groups in place (its own field); it stays open.
                let settings_open = matches!(self.dialog, Some(crate::dialogs::Dialog::Settings(_)));
                if !settings_open && let Some(g) = self.tabs.group(&group) {
                    let dialog = crate::dialogs::group_name::GroupName::new(group, g.name.clone(), g.color, new);
                    self.dialog = Some(crate::dialogs::Dialog::GroupName(dialog));
                }
            }
            BarAction::FolderColor { path, color } => {
                shared.settings.folder_colors.set(&path, color);
                shared.save_settings();
            }
            BarAction::MergeWindow(pointer) => shared.requests.push(Request::MergeWindow(pointer)),
            BarAction::LeftWindow => {
                if self.start_native_tab_drag() {
                    self.tabs.mark_native_drag();
                    // The system has the pointer now: egui must not wait for the button release.
                    shared.requests.push(Request::ReleasePointer);
                }
            }
        }
    }

    /// Watches the folders of the tabs that have a list; reloads the ones that changed.
    fn watch_folders(&mut self, ctx: &egui::Context, settings: &filemar_core::settings::Settings) {
        let Some(watch) = &mut self.watch else { return };
        let second = self.second.as_ref().map(|s| s.list.folder());
        let folders = self
            .tabs
            .tabs
            .iter()
            .filter_map(|t| t.list.as_ref().map(|l| l.folder()))
            .chain(second)
            .filter(|f| !crate::archive::in_zip(f) && !filemar_core::virtual_folder::is_virtual(f));
        watch.sync(folders);
        let mut changed = Vec::new();
        watch.changed(ctx, &mut changed);
        let active = self.tabs.active;
        for (i, tab) in self.tabs.tabs.iter_mut().enumerate() {
            if i != active
                && let Some(list) = &mut tab.list
            {
                list.receive_in_background(settings);
            }
        }
        for (folder, what) in changed {
            if let Some(second) = &mut self.second
                && second.list.folder() == folder
            {
                second.list.folder_changed(what.clone(), true);
            }
            let active = self.tabs.active;
            let mut what = Some(what);
            // Several tabs may show the folder: the visible one merges the entries, the others reload when shown.
            let tabs = self
                .tabs
                .tabs
                .iter_mut()
                .enumerate()
                .filter(|(_, t)| t.list.as_ref().is_some_and(|l| l.folder() == folder));
            let mut order: Vec<_> = tabs.collect();
            order.sort_by_key(|(i, _)| *i != active);
            for (i, tab) in order {
                let Some(list) = &mut tab.list else { continue };
                let change = what.take().unwrap_or(crate::watch::Changed::All);
                list.folder_changed(change, i == active);
            }
        }
    }

    /// Removes all tabs of this window as a bundle (the window merges into another one).
    pub fn take_all_tabs(&mut self) -> TabBundle {
        self.tabs.take_all()
    }
}

impl App {
    /// The selected folders (or the shown folder) each in a new window.
    pub(super) fn open_in_new_windows(&mut self, shared: &mut Shared) {
        let Some(list) = self.list() else { return };
        let mut folders = list.selected_folder_paths();
        if folders.is_empty() {
            folders.push(list.folder().to_path_buf());
        }
        for folder in folders {
            shared.requests.push(Request::NewWindow(single_tab(folder)));
        }
    }
}

pub(super) fn single_tab(path: PathBuf) -> TabBundle {
    let tab = TabState { path: path.to_string_lossy().into_owned(), ..Default::default() };
    TabBundle { tabs: vec![tab], groups: Vec::new(), active: 0 }
}
