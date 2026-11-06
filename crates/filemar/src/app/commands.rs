//! What the commands of the registry do, and their state (enabled, checked).

use super::{App, Request, Shared};
use crate::commands::{Cmd, Command, NO_FOLDER_COLOR};
use crate::tabs::menu::{self, TabCmd};
use egui::ViewportCommand;
use filemar_core::folder_colors::PALETTE;
use filemar_core::history::FolderList;

impl App {
    /// Runs `cmd` if it is ready and enabled.
    pub(super) fn run_command(&mut self, ctx: &egui::Context, cmd: Cmd, shared: &mut Shared) {
        if !Command::get(cmd).ready || !self.command_enabled(cmd, shared) || self.modal_open() {
            return;
        }
        match cmd {
            Cmd::CloseWindow => ctx.send_viewport_cmd(ViewportCommand::Close),
            Cmd::Exit => shared.requests.push(Request::Exit),
            Cmd::NewWindow => {
                let path = self.tabs.active_tab().path.clone();
                shared.requests.push(Request::NewWindow(super::navigation::single_tab(path)));
            }
            Cmd::ReopenClosedWindow => shared.requests.push(Request::ReopenClosedWindow),
            Cmd::FullScreen => {
                let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!full));
            }
            Cmd::AlwaysShowMenuBar => {
                shared.settings.always_show_menu = !shared.settings.always_show_menu;
                self.menu_bar_open = false;
                shared.save_settings();
            }
            Cmd::Theme(theme) => {
                shared.settings.theme = theme;
                shared.save_settings();
            }
            Cmd::CommandPalette => self.palette.toggle(),
            Cmd::HiddenItems => {
                shared.settings.show_hidden = !shared.settings.show_hidden;
                shared.save_settings();
            }
            Cmd::ShowThumbnails => {
                shared.settings.show_thumbnails = !shared.settings.show_thumbnails;
                shared.save_settings();
            }
            Cmd::Sidebar => {
                shared.settings.show_sidebar = !shared.settings.show_sidebar;
                shared.save_settings();
            }
            Cmd::ToggleFavorite => {
                let path = self.tabs.active_tab().path.to_string_lossy().into_owned();
                let case = shared.platform.path_case();
                if !shared.settings.favorites.remove_folder(&path, case) {
                    shared.settings.favorites.add_folder(&path, case);
                }
                shared.save_settings();
            }
            Cmd::Back => self.go_back(shared),
            Cmd::Forward => self.go_forward(shared),
            Cmd::ParentFolder => self.go_up(shared),
            Cmd::EnterAddress => {
                let path = self.tabs.active_tab().path.clone();
                self.nav.begin_edit(&path);
            }
            Cmd::RecentFolders => self.nav.open_recent(),
            Cmd::ListAllTabs => self.tabs.bar.open_list(),
            Cmd::Undo => self.undo(ctx, shared),
            Cmd::Delete => self.delete_selected(false, shared),
            Cmd::DeletePermanently => self.delete_selected(true, shared),
            Cmd::ShowFileOperations => self.ops.panel_open = true,
            Cmd::Cut => self.copy_to_clipboard(ctx, true, shared),
            Cmd::Copy => self.copy_to_clipboard(ctx, false, shared),
            Cmd::Paste => self.paste(ctx, None, shared),
            Cmd::PasteIntoFolder => {
                let folder = self.selected_single_folder();
                self.paste(ctx, folder, shared);
            }
            Cmd::ShowMoreOptions => self.native_menu(ctx, shared),
            Cmd::SortBy(key) => {
                let sort = &mut shared.settings.sort;
                if sort.key != key {
                    sort.key = key;
                    sort.descending = key.starts_descending();
                }
                shared.save_settings();
            }
            Cmd::SortDescending(descending) => {
                shared.settings.sort.descending = descending;
                shared.save_settings();
            }
            _ => {
                if let Some(tab_cmd) = self.tab_command(cmd) {
                    menu::apply(&mut self.tabs, tab_cmd, &mut self.bar_actions);
                } else {
                    self.run_list_command(ctx, cmd, shared);
                }
            }
        }
        // A menu bar shown with Alt goes away again once it has done its job.
        if cmd != Cmd::AlwaysShowMenuBar {
            self.menu_bar_open = false;
        }
    }

    /// Tab commands, applied like the tab bar's own (closing the last tab closes the window).
    fn tab_command(&self, cmd: Cmd) -> Option<TabCmd> {
        let active = self.tabs.active;
        let n = self.tabs.tabs.len();
        Some(match cmd {
            Cmd::NewTab => TabCmd::NewTab,
            Cmd::CloseTab => TabCmd::Close(active),
            Cmd::ReopenClosedTab => TabCmd::ReopenClosed,
            Cmd::DuplicateTab => TabCmd::Duplicate(active),
            Cmd::NextTab => TabCmd::Activate((active + 1) % n),
            Cmd::PreviousTab => TabCmd::Activate((active + n - 1) % n),
            Cmd::SwitchTab(9) => TabCmd::Activate(n - 1),
            Cmd::SwitchTab(k) => TabCmd::Activate((k as usize).saturating_sub(1).min(n - 1)),
            Cmd::MoveTabToNewWindow => TabCmd::MoveToNewWindow(active),
            Cmd::CloseOtherTabs => TabCmd::CloseOthers(active),
            Cmd::CloseTabsToRight => TabCmd::CloseRight(active),
            Cmd::AddTabToNewGroup => TabCmd::AddToNewGroup(active),
            Cmd::RemoveTabFromGroup => TabCmd::RemoveFromGroup(active),
            _ => return None,
        })
    }

    /// Commands acting on the file list of the active tab.
    fn run_list_command(&mut self, ctx: &egui::Context, cmd: Cmd, shared: &mut Shared) {
        let Some(list) = self.tabs.active_list_mut() else { return };
        let settings = &mut shared.settings;
        match cmd {
            Cmd::Open => list.open_selected(settings),
            Cmd::OpenInNewTab => list.open_selected_in_new_tabs(),
            Cmd::Refresh => list.refresh(),
            Cmd::SelectAll => list.select_all(),
            Cmd::InvertSelection => list.invert_selection(),
            Cmd::Rename => list.begin_rename(),
            Cmd::NewFolder => list.create_new(true),
            Cmd::NewTextDocument => list.create_new(false),
            Cmd::CopyPath => ctx.copy_text(list.selected_paths_text()),
            Cmd::View(mode) => {
                list.set_mode(mode, settings);
                shared.save_settings();
            }
            Cmd::FolderColor(index) => {
                let color = (index != NO_FOLDER_COLOR).then(|| PALETTE[index as usize % PALETTE.len()].1);
                list.set_folder_color(color, settings);
                shared.save_settings();
            }
            _ => {}
        }
    }

    /// Whether `cmd` can run in the current state (context-dependent commands are disabled, not hidden).
    pub(super) fn command_enabled(&self, cmd: Cmd, shared: &Shared) -> bool {
        let tab = self.tabs.active_tab();
        let n = self.tabs.tabs.len();
        match cmd {
            Cmd::Back => !tab.history.back.is_empty(),
            Cmd::Forward => !tab.history.forward.is_empty(),
            Cmd::ParentFolder => tab.path.parent().is_some(),
            Cmd::ReopenClosedTab => self.tabs.can_reopen(),
            Cmd::ReopenClosedWindow => !shared.session.closed_windows.is_empty(),
            Cmd::MoveTabToNewWindow | Cmd::CloseOtherTabs => n > 1,
            Cmd::CloseTabsToRight => self.tabs.active + 1 < n,
            Cmd::RemoveTabFromGroup => tab.group.is_some(),
            Cmd::NextTab | Cmd::PreviousTab => n > 1,
            Cmd::SwitchTab(k) => k == 9 || (k as usize) <= n,
            Cmd::Undo => self.can_undo(),
            _ => {
                let Some(list) = self.tabs.active_list() else { return true };
                match cmd {
                    Cmd::Open | Cmd::Rename | Cmd::Delete | Cmd::DeletePermanently => list.has_selection(),
                    Cmd::Cut | Cmd::Copy => list.has_selection(),
                    Cmd::PasteIntoFolder => self.selected_single_folder().is_some(),
                    Cmd::OpenInNewTab => list.selected_folders() > 0,
                    Cmd::FolderColor(_) => list.selected_folders() > 0,
                    _ => true,
                }
            }
        }
    }

    /// `Some(state)` for toggles and choices, shown as a check mark.
    pub(super) fn command_checked(&self, ctx: &egui::Context, cmd: Cmd, shared: &Shared) -> Option<bool> {
        let s = &shared.settings;
        match cmd {
            Cmd::AlwaysShowMenuBar => Some(s.always_show_menu),
            Cmd::FullScreen => Some(ctx.input(|i| i.viewport().fullscreen.unwrap_or(false))),
            Cmd::Theme(theme) => Some(s.theme == theme),
            Cmd::HiddenItems => Some(s.show_hidden),
            Cmd::ShowThumbnails => Some(s.show_thumbnails),
            Cmd::Sidebar => Some(s.show_sidebar),
            Cmd::ToggleFavorite => {
                let path = self.tabs.active_tab().path.to_string_lossy();
                let case = shared.platform.path_case();
                Some(s.favorites.iter().any(|f| case.eq(f, &path)))
            }
            Cmd::View(mode) => self.tabs.active_list().map(|l| l.mode() == mode),
            Cmd::SortBy(key) => Some(s.sort.key == key),
            Cmd::SortDescending(descending) => Some(s.sort.descending == descending),
            Cmd::SwitchTab(k) => Some(if k == 9 {
                self.tabs.active + 1 == self.tabs.tabs.len()
            } else {
                self.tabs.active + 1 == k as usize
            }),
            _ => None,
        }
    }

    /// "Ctrl+Shift+P" style text for the command's shortcut.
    pub(super) fn shortcut_text(ctx: &egui::Context, cmd: Cmd) -> Option<String> {
        Command::get(cmd).shortcut.map(|s| ctx.format_shortcut(&s))
    }
}
