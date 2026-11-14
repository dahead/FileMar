//! What the commands do (the registry in `crate::commands` only describes them). Commands whose UI is not ported
//! yet do nothing; each port stage adds its arms here.

use super::Root;
use crate::commands::Cmd;
use crate::nav::NavAction;
use crate::prefs::Page;
use crate::shared::Shared;
use crate::tabs::menu::TabCmd;
use crate::windows;
use filemar_core::history::FolderList;
use gpui::{BorrowAppContext as _, Context, Window, point, px};

impl Root {
    pub fn run_command(&mut self, cmd: Cmd, window: &mut Window, cx: &mut Context<Self>) {
        if self.chrome.overlay.is_some() || !self.command_enabled(cmd, cx) {
            return;
        }
        // In a plugin's level the plugin may carry out the command instead.
        if let Some(key) = self.takeover_key(cmd, cx) {
            self.run_plugin_command(&key, None, cx);
            cx.notify();
            return;
        }
        if let Some(tab_cmd) = self.tab_command(cmd) {
            self.tab_cmd(tab_cmd, window, cx);
            cx.notify();
            return;
        }
        if self.run_trash_command(cmd, window, cx)
            || self.run_file_command(cmd, window, cx)
            || self.run_node_command(cmd, window, cx)
        {
            cx.notify();
            return;
        }
        let list = self.active_list();
        match cmd {
            Cmd::Back | Cmd::Forward | Cmd::ParentFolder if self.second_has_focus() => {
                let action = match cmd {
                    Cmd::Back => NavAction::Back,
                    Cmd::Forward => NavAction::Forward,
                    _ => NavAction::Up,
                };
                self.second_nav(action, cx);
            }
            Cmd::Back => self.history_jump(true, 1, cx),
            Cmd::Forward => self.history_jump(false, 1, cx),
            Cmd::ParentFolder => self.go_up(cx),
            Cmd::Filter | Cmd::SearchSubfolders | Cmd::SearchContents => {
                if let Some(scope) = crate::find::command_scope(cmd) {
                    self.focus_search(scope, window, cx);
                }
            }
            Cmd::SecondList => self.toggle_second_list(window, cx),
            Cmd::EnterAddress => self.begin_address_edit(window, cx),
            Cmd::RecentFolders => {
                let x = f32::from(window.viewport_size().width) - 340.0;
                self.open_recent_menu(point(px(x.max(0.0)), px(m_nav_bottom())), window, cx);
            }
            Cmd::ListAllTabs => self.open_tab_list(window, cx),
            Cmd::TabSessions => self.open_tab_sessions(window, cx),
            Cmd::NewWindow => {
                let path = self.tabs.active_tab().path.clone();
                self.open_new_window(&path, cx);
            }
            Cmd::OpenInNewWindow => {
                // The selected folders each in a new window, else the shown folder.
                let mut folders = list.map(|l| l.read(cx).selected_folder_paths()).unwrap_or_default();
                if folders.is_empty() {
                    folders.push(std::path::PathBuf::from(&self.tabs.active_tab().path));
                }
                for folder in folders {
                    self.open_new_window(&folder, cx);
                }
            }
            Cmd::ReopenClosedWindow => cx.defer(windows::reopen_closed),
            Cmd::CloseWindow => self.close_window(window, cx),
            Cmd::FullScreen => self.toggle_full_screen(window),
            Cmd::FullScreenCycle => self.cycle_full_screen(window),
            Cmd::FocusNextPane => self.cycle_focus(true, window, cx),
            Cmd::FocusPreviousPane => self.cycle_focus(false, window, cx),
            Cmd::ConnectToServer => self.open_connect_server(window, cx),
            Cmd::MapNetworkDrive | Cmd::DisconnectNetworkDrive => {
                let shared = Shared::get(cx);
                shared.network.dialog(shared.platform, cmd == Cmd::MapNetworkDrive);
            }
            Cmd::Sidebar => toggle(cx, |s| &mut s.show_sidebar),
            Cmd::StatusBar => toggle(cx, |s| &mut s.show_status_bar),
            Cmd::CommandBar => toggle(cx, |s| &mut s.show_command_bar),
            Cmd::AddToFavorites | Cmd::RemoveFromFavorites => self.favorite_selection(cmd == Cmd::AddToFavorites, cx),
            Cmd::ToggleFavorite if self.toggle_container_favorite(cx) => {}
            Cmd::ToggleFavorite => {
                let path = self.tabs.active_tab().path.to_string_lossy().into_owned();
                cx.update_global::<Shared, _>(|s, _| {
                    let case = s.platform.path_case();
                    if !s.settings.favorites.remove_folder(&path, case) {
                        s.settings.favorites.add_folder(&path, case);
                    }
                    s.save_settings();
                });
            }
            // Every list follows the setting (details views regroup), also the active one if a plugin grouped it.
            Cmd::GroupBy(by) => {
                if let Some(list) = &list {
                    list.update(cx, |l, cx| l.end_own_grouping(cx));
                }
                cx.update_global::<Shared, _>(|s, _| {
                    s.settings.group_by = by;
                    s.settings.group_by_plugin.clear();
                    s.save_settings();
                });
            }
            Cmd::Theme(theme) => cx.update_global::<Shared, _>(|s, _| {
                s.settings.theme = theme;
                s.save_settings();
            }),
            Cmd::CommandPalette => self.toggle_palette(super::palette::PaletteMode::Commands, window, cx),
            Cmd::QuickJump => self.toggle_palette(super::palette::PaletteMode::Jump, window, cx),
            Cmd::RecentFiles => self.toggle_palette(super::palette::PaletteMode::Files, window, cx),
            Cmd::AlwaysShowMenuBar => cx.update_global::<Shared, _>(|s, _| {
                s.settings.always_show_menu = !s.settings.always_show_menu;
                s.save_settings();
            }),
            Cmd::Undo
            | Cmd::Redo
            | Cmd::Delete
            | Cmd::DeletePermanently
            | Cmd::ShowFileOperations
            | Cmd::Cut
            | Cmd::Copy
            | Cmd::Paste
            | Cmd::PasteIntoFolder
            | Cmd::PasteAsLink
            | Cmd::PasteAsHardLink
            | Cmd::ExtractHere
            | Cmd::ExtractTo
            | Cmd::CompressToZip
            | Cmd::CreateShortcut
            | Cmd::OpenWith
            | Cmd::RunAsAdmin
            | Cmd::ShowMoreOptions
            | Cmd::OpenInSystemFileManager
            | Cmd::OpenInTerminal
            | Cmd::CopyToSecondList
            | Cmd::MoveToSecondList
            | Cmd::FolderColor(_) => self.run_ops_command(cmd, window, cx),
            Cmd::QuickLook | Cmd::PreviewPane => {
                self.run_preview_command(cmd, cx);
            }
            Cmd::ToggleShell
            | Cmd::NewShell
            | Cmd::NewShellTab
            | Cmd::ShellsBelow
            | Cmd::ShellFollowsFolder
            | Cmd::RestartShell
            | Cmd::CloseShell
            | Cmd::MoveShellToTab
            | Cmd::MoveShellToFolderTab
            | Cmd::ClearScrollback
            | Cmd::RestartAsAdmin
            | Cmd::ShellAsOtherUser => self.run_shell_command(cmd, window, cx),
            Cmd::Settings => self.open_settings(Page::General, window, cx),
            Cmd::EditCustomCommands => self.open_settings(Page::Commands, window, cx),
            Cmd::KeyboardShortcuts => self.open_settings(Page::Shortcuts, window, cx),
            Cmd::About => self.open_settings(Page::About, window, cx),
            Cmd::CheckForUpdates => {
                Shared::get(cx).update.check_now();
                self.open_settings(Page::Updates, window, cx);
            }
            // The selected items; the shown folder while nothing is selected.
            Cmd::Properties => {
                if let Some(list) = list {
                    let list = list.read(cx);
                    let mut paths = list.selected_paths();
                    // The items of This PC are drives.
                    let volumes = !paths.is_empty() && filemar_core::virtual_folder::is_this_pc(list.folder());
                    if paths.is_empty() {
                        paths.push(list.folder().to_path_buf());
                    }
                    self.open_properties(paths, volumes, window, cx);
                }
            }
            // A single selected folder, else the shown one.
            Cmd::DiskUsage => {
                if let Some(list) = list {
                    let list = list.read(cx);
                    let items = list.selected_items();
                    let folder = match items.as_slice() {
                        [(path, true)] => path.clone(),
                        _ => list.folder().to_path_buf(),
                    };
                    self.open_disk_usage(folder, window, cx);
                }
            }
            Cmd::RenameMultiple => self.batch_rename_selected(window, cx),
            Cmd::SelectByPattern | Cmd::DeselectByPattern => {
                self.open_pattern_select(cmd == Cmd::SelectByPattern, window, cx);
            }
            Cmd::Rename if list.is_some_and(|l| l.read(cx).selected_count() > 1) => {
                self.batch_rename_selected(window, cx);
            }
            Cmd::Exit => self.request_exit(window, cx),
            _ => self.run_list_command(cmd, window, cx),
        }
        cx.notify();
    }

    /// Tab commands, applied like the tab bar's own (closing the last tab closes the window).
    fn tab_command(&self, cmd: Cmd) -> Option<TabCmd> {
        let (tabs, active) = (&self.tabs.tabs, self.tabs.active);
        let n = tabs.len();
        let id = |i: usize| tabs[i].id;
        let active_id = id(active);
        Some(match cmd {
            Cmd::NewTab => TabCmd::NewTab,
            Cmd::CloseTab => TabCmd::Close(active_id),
            Cmd::ReopenClosedTab => TabCmd::ReopenClosed,
            Cmd::DuplicateTab => TabCmd::Duplicate(active_id),
            Cmd::PinTab => TabCmd::Pin(active_id, !self.tabs.active_tab().pinned),
            Cmd::NextTab => TabCmd::Activate(id((active + 1) % n)),
            Cmd::PreviousTab => TabCmd::Activate(id((active + n - 1) % n)),
            Cmd::SwitchTab(9) => TabCmd::Activate(id(n - 1)),
            Cmd::SwitchTab(k) => TabCmd::Activate(id((k as usize).saturating_sub(1).min(n - 1))),
            Cmd::MoveTabToNewWindow => TabCmd::MoveToNewWindow(active_id),
            Cmd::CloseOtherTabs => TabCmd::CloseOthers(active_id),
            Cmd::CloseTabsToRight => TabCmd::CloseRight(active_id),
            Cmd::AddTabToNewGroup => TabCmd::AddToNewGroup(active_id),
            Cmd::RemoveTabFromGroup => TabCmd::RemoveFromGroup(active_id),
            _ => return None,
        })
    }
}

/// Bottom of the navigation bar (where its drop-downs open).
fn m_nav_bottom() -> f32 {
    crate::theme::metrics::TITLE_BAR_HEIGHT + crate::theme::metrics::NAV_BAR_HEIGHT - 4.0
}

/// Flips a boolean setting and saves it.
fn toggle(cx: &mut Context<Root>, field: fn(&mut filemar_core::settings::Settings) -> &mut bool) {
    cx.update_global::<Shared, _>(|s, _| {
        let value = field(&mut s.settings);
        *value = !*value;
        s.save_settings();
    });
}
