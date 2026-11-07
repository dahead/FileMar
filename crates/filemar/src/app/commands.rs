//! What the commands of the registry do, and their state (enabled, checked).

use super::{App, Request, Shared};
use crate::commands::{Cmd, Command, NO_FOLDER_COLOR};
use crate::list::Scope;
use crate::tabs::menu::{self, TabCmd};
use egui::ViewportCommand;
use filemar_core::copy_path::PathFormat;
use filemar_core::folder_colors::PALETTE;
use filemar_core::history::FolderList;

/// The custom commands for the palette: (index, name).
fn custom_names(shared: &Shared) -> Vec<(usize, String)> {
    let commands = shared.settings.custom_commands.iter().enumerate();
    commands.filter(|(_, c)| !c.program.trim().is_empty()).map(|(i, c)| (i, c.name.clone())).collect()
}

impl App {
    /// Runs custom command `index` on the focused list's selection.
    pub(super) fn run_custom_command(&mut self, index: usize, shared: &Shared) {
        let Some(command) = shared.settings.custom_commands.get(index) else { return };
        let Some(list) = self.list_mut() else { return };
        if list.custom_applies(command) {
            list.run_custom(command);
        } else {
            list.show_message(filemar_core::tf!("“{}” does not apply to the selection.", command.name), true);
        }
    }

    /// Runs `cmd` if it is ready and enabled.
    pub(super) fn run_command(&mut self, ctx: &egui::Context, cmd: Cmd, shared: &mut Shared) {
        if !Command::get(cmd).shown() || !self.command_enabled(cmd, shared) || self.modal_open() {
            return;
        }
        match cmd {
            Cmd::CloseWindow => ctx.send_viewport_cmd(ViewportCommand::Close),
            Cmd::Exit => shared.requests.push(Request::Exit),
            Cmd::RestartAsAdmin => shared.requests.push(Request::RestartElevated),
            Cmd::ShellAsOtherUser => self.shell_as_other_user(shared),
            Cmd::NewWindow => {
                let path = self.tabs.active_tab().path.clone();
                shared.requests.push(Request::NewWindow(super::navigation::single_tab(path)));
            }
            Cmd::ReopenClosedWindow => shared.requests.push(Request::ReopenClosedWindow),
            Cmd::OpenInNewWindow => self.open_in_new_windows(shared),
            Cmd::FullScreen => self.toggle_full_screen(ctx),
            Cmd::FullScreenCycle => self.cycle_full_screen(ctx),
            Cmd::FocusNextPane => self.cycle_focus(ctx, true, shared),
            Cmd::FocusPreviousPane => self.cycle_focus(ctx, false, shared),
            Cmd::AlwaysShowMenuBar => {
                shared.settings.always_show_menu = !shared.settings.always_show_menu;
                self.menu_bar_open = false;
                shared.save_settings();
            }
            Cmd::Theme(theme) => {
                shared.settings.theme = theme;
                shared.save_settings();
            }
            Cmd::CommandPalette => self.palette.toggle(custom_names(shared)),
            Cmd::QuickJump => {
                let sources = self.jump_sources(shared);
                self.palette.toggle_jump(sources);
            }
            Cmd::HiddenItems => {
                shared.settings.show_hidden = !shared.settings.show_hidden;
                shared.save_settings();
            }
            Cmd::ShowThumbnails => {
                shared.settings.show_thumbnails = !shared.settings.show_thumbnails;
                shared.save_settings();
            }
            Cmd::PreviewPane => {
                shared.settings.show_preview = !shared.settings.show_preview;
                shared.save_settings();
            }
            Cmd::Filter | Cmd::SearchSubfolders | Cmd::SearchContents => {
                // The search box belongs to the tab's list.
                self.second_focused = false;
                let scope = match cmd {
                    Cmd::Filter => Scope::Folder,
                    Cmd::SearchSubfolders => Scope::Subfolders,
                    _ => Scope::Contents,
                };
                if let Some(list) = self.tabs.active_list_mut() {
                    list.focus_find(scope, &shared.settings);
                }
            }
            Cmd::Properties => self.open_properties(ctx, shared),
            Cmd::OpenWith | Cmd::RunAsAdmin | Cmd::OpenInSystemFileManager => self.open_externally(ctx, cmd, shared),
            Cmd::Settings => self.open_settings(ctx, crate::prefs::Page::General, shared),
            Cmd::DiskUsage => {
                let Some(list) = self.list() else { return };
                let folder = self.selected_single_folder().unwrap_or_else(|| list.folder().to_path_buf());
                let dialog = crate::dialogs::disk_usage::DiskUsage::open(shared.platform, folder, ctx);
                self.dialog = Some(crate::dialogs::Dialog::DiskUsage(Box::new(dialog)));
            }
            Cmd::MapNetworkDrive => shared.network.dialog(shared.platform, true),
            Cmd::DisconnectNetworkDrive => shared.network.dialog(shared.platform, false),
            Cmd::EditCustomCommands => self.open_settings(ctx, crate::prefs::Page::Commands, shared),
            Cmd::KeyboardShortcuts => self.open_settings(ctx, crate::prefs::Page::Shortcuts, shared),
            Cmd::About => self.open_settings(ctx, crate::prefs::Page::About, shared),
            Cmd::CheckForUpdates => {
                shared.update.check_now();
                self.open_settings(ctx, crate::prefs::Page::Updates, shared);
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
            | Cmd::ClearScrollback => self.run_shell_command(ctx, cmd, shared),
            Cmd::SecondList => self.toggle_second_list(ctx, shared),
            Cmd::CompareLists => self.toggle_compare(ctx, shared),
            Cmd::CopyToSecondList => self.transfer_to_other(filemar_core::file_ops::OpKind::Copy, shared),
            Cmd::MoveToSecondList => self.transfer_to_other(filemar_core::file_ops::OpKind::Move, shared),
            Cmd::ExtractHere => self.extract_here(ctx),
            Cmd::ExtractTo => self.open_extract_to(),
            Cmd::CompressToZip => self.compress_selected(ctx),
            Cmd::RenameMultiple => self.open_batch_rename(shared),
            Cmd::Rename if self.list().is_some_and(|l| l.selected_count() > 1) => self.open_batch_rename(shared),
            Cmd::QuickLook => {
                // Without a selection there is nothing to look at: Space then does nothing (closing always works).
                let selected = self.list().is_some_and(|l| l.has_selection());
                if let Some(q) = &mut self.quick_look {
                    q.open = !q.open && selected;
                }
            }
            Cmd::Sidebar => {
                shared.settings.show_sidebar = !shared.settings.show_sidebar;
                shared.save_settings();
            }
            Cmd::StatusBar => {
                shared.settings.show_status_bar = !shared.settings.show_status_bar;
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
            Cmd::RecentFiles => self.palette.toggle_files(shared.session.recent_files.0.clone()),
            Cmd::ListAllTabs => self.tabs.bar.open_list(),
            Cmd::TabSessions => self.dialog = Some(crate::dialogs::Dialog::TabSessions(Default::default())),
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

    /// Tabs and folders for quick jump.
    fn jump_sources(&self, shared: &Shared) -> super::palette::JumpSources {
        let mut sources = super::palette::JumpSources::default();
        for (i, tab) in self.tabs.tabs.iter().enumerate() {
            sources.tabs.push((i, tab.title().into_owned(), tab.path.to_string_lossy().into_owned()));
        }
        let s = &shared.settings;
        sources.folders.extend(s.favorites.iter().map(|f| (f.clone(), "Favorite")));
        sources.folders.extend(s.pinned_folders.iter().map(|f| (f.clone(), "Pinned")));
        let current = self.tabs.active_tab().path.to_string_lossy();
        let case = shared.platform.path_case();
        sources
            .folders
            .extend(shared.session.recent_folders.menu(&current, 30, case).map(|f| (f.to_owned(), "Recent")));
        sources.files.extend(shared.session.recent_files.0.iter().take(30).cloned());
        sources.custom = custom_names(shared);
        sources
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
            Cmd::PinTab => TabCmd::Pin(active, !self.tabs.active_tab().pinned),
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
        let Some(list) = self.list_mut() else { return };
        let settings = &mut shared.settings;
        match cmd {
            Cmd::Open => list.open_selected(settings),
            Cmd::OpenInNewTab => list.open_selected_in_new_tabs(),
            Cmd::OpenFileLocation => list.open_file_location(settings),
            Cmd::OpenInTerminal => list.open_terminal(),
            Cmd::CreateShortcut => list.create_shortcuts(),
            Cmd::Refresh => list.refresh(),
            Cmd::SelectAll => list.select_all(),
            Cmd::InvertSelection => list.invert_selection(),
            Cmd::SelectDifferences => list.select_differences(),
            Cmd::Rename => list.begin_rename(),
            Cmd::NewFolder => list.create_new(true),
            Cmd::NewTextDocument => list.create_new(false),
            Cmd::CopyPath => ctx.copy_text(list.selected_paths_as(PathFormat::Full)),
            Cmd::CopyPathAs(format) => ctx.copy_text(list.selected_paths_as(format)),
            Cmd::CopyHash => list.copy_hashes(shared.settings.hash_algorithm),
            Cmd::CalculateFolderSizes => list.calculate_folder_sizes(),
            Cmd::View(mode) => {
                list.set_mode(mode, settings);
                shared.save_settings();
            }
            Cmd::Zoom(larger) => {
                let mode = list.mode();
                if let Some(size) = filemar_core::zoom::step(mode, settings.icon_size(mode), larger) {
                    settings.set_icon_size(mode, size);
                    shared.save_settings();
                }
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
            Cmd::ParentFolder => filemar_core::virtual_folder::parent(&tab.path, true).is_some(),
            Cmd::ReopenClosedTab => self.tabs.can_reopen(),
            Cmd::ReopenClosedWindow => !shared.session.closed_windows.is_empty(),
            Cmd::MoveTabToNewWindow | Cmd::CloseOtherTabs => n > 1,
            Cmd::CloseTabsToRight => self.tabs.active + 1 < n,
            Cmd::RemoveTabFromGroup => tab.group.is_some(),
            Cmd::NextTab | Cmd::PreviousTab => n > 1,
            Cmd::SwitchTab(k) => k == 9 || (k as usize) <= n,
            Cmd::Undo => self.can_undo(),
            _ if self.shell_command_enabled(cmd).is_some() => self.shell_command_enabled(cmd).unwrap_or(true),
            _ => {
                let Some(list) = self.list() else { return true };
                match cmd {
                    Cmd::Rename | Cmd::Delete | Cmd::DeletePermanently | Cmd::Cut => {
                        list.has_selection() && !list.is_read_only()
                    }
                    Cmd::RenameMultiple => list.selected_count() > 1 && !list.is_read_only(),
                    Cmd::Paste | Cmd::NewFolder | Cmd::NewTextDocument | Cmd::FolderColor(_) | Cmd::PasteIntoFolder
                        if list.is_read_only() =>
                    {
                        false
                    }
                    Cmd::ExtractHere | Cmd::ExtractTo => list.selected_zips() > 0,
                    Cmd::OpenWith | Cmd::RunAsAdmin => {
                        list.selected_count() == 1 && list.selected_folders() == 0 && !list.is_read_only()
                    }
                    Cmd::OpenInSystemFileManager | Cmd::CalculateFolderSizes | Cmd::DiskUsage => !list.is_read_only(),
                    Cmd::CompressToZip => list.has_selection() && !list.is_read_only(),
                    Cmd::Open => list.has_selection(),
                    Cmd::QuickLook => list.has_selection() || self.quick_look.as_ref().is_some_and(|q| q.open),
                    Cmd::SelectDifferences => list.is_comparing(),
                    Cmd::CopyHash => list.selected_files() > 0 && !list.is_read_only(),
                    Cmd::Copy => list.has_selection(),
                    Cmd::CopyToSecondList => self.second.is_some() && list.has_selection(),
                    Cmd::MoveToSecondList => self.second.is_some() && list.has_selection() && !list.is_read_only(),
                    Cmd::PasteIntoFolder => self.selected_single_folder().is_some(),
                    Cmd::OpenInNewTab => list.selected_folders() > 0,
                    Cmd::OpenFileLocation => list.can_open_location(),
                    Cmd::CreateShortcut => list.has_selection() && !list.is_read_only(),
                    Cmd::OpenInTerminal => !list.is_read_only(),
                    Cmd::FolderColor(_) => list.selected_folders() > 0,
                    _ => true,
                }
            }
        }
    }

    /// `Some(state)` for toggles and choices, shown as a check mark.
    pub(super) fn command_checked(&self, ctx: &egui::Context, cmd: Cmd, shared: &Shared) -> Option<bool> {
        if let Some(checked) = self.shell_command_checked(cmd, shared) {
            return Some(checked);
        }
        let s = &shared.settings;
        match cmd {
            Cmd::AlwaysShowMenuBar => Some(s.always_show_menu),
            Cmd::FullScreen => Some(ctx.input(|i| i.viewport().fullscreen.unwrap_or(false))),
            Cmd::FullScreenCycle => Some(self.tab_only),
            Cmd::Theme(theme) => Some(s.theme == theme),
            Cmd::HiddenItems => Some(s.show_hidden),
            Cmd::ShowThumbnails => Some(s.show_thumbnails),
            Cmd::Sidebar => Some(s.show_sidebar),
            Cmd::StatusBar => Some(s.show_status_bar),
            Cmd::PreviewPane => Some(s.show_preview),
            Cmd::SecondList => Some(self.second.is_some()),
            Cmd::CompareLists => Some(self.compare.on && self.second.is_some()),
            Cmd::PinTab => Some(self.tabs.active_tab().pinned),
            Cmd::QuickLook => Some(self.quick_look.as_ref().is_some_and(|q| q.open)),
            Cmd::ToggleFavorite => {
                let path = self.tabs.active_tab().path.to_string_lossy();
                let case = shared.platform.path_case();
                Some(s.favorites.iter().any(|f| case.eq(f, &path)))
            }
            Cmd::View(mode) => self.list().map(|l| l.mode() == mode),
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
    pub(super) fn shortcut_text(_ctx: &egui::Context, cmd: Cmd) -> Option<String> {
        Command::get(cmd).shortcut_label()
    }
}
