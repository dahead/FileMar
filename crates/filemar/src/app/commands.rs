//! What the commands do (the registry in `crate::commands` only describes them). Commands whose UI is not ported
//! yet do nothing; each port stage adds its arms here.

use super::Root;
use crate::commands::Cmd;
use crate::prefs::Page;
use crate::shared::Shared;
use crate::tabs::menu::TabCmd;
use crate::window_list;
use filemar_core::navigation::{Favorite, Favorites as _};
use gpui::{BorrowAppContext as _, Context, Window, point, px};

impl Root {
    pub(crate) fn run_command(&mut self, cmd: Cmd, window: &mut Window, cx: &mut Context<Self>) {
        if self.chrome.overlay().is_some() {
            return;
        }
        // Zoom acts on the pane with the keyboard: the navigation pane zooms whatever the list could do.
        if let Cmd::Zoom(larger) = cmd
            && self.chrome.sidebar_focus().is_focused(window)
        {
            self.zoom_sidebar(larger, cx);
            return;
        }
        if !self.command_enabled(cmd, cx) {
            return;
        }
        if let Some(tab_cmd) = self.tab_command(cmd) {
            self.tab_cmd(tab_cmd, window, cx);
            cx.notify();
            return;
        }
        if self.run_trash_command(cmd, window, cx) {
            cx.notify();
            return;
        }
        let list = self.active_list();
        match cmd {
            Cmd::Back => self.history_jump(true, 1, cx),
            Cmd::Forward => self.history_jump(false, 1, cx),
            Cmd::ParentFolder => self.go_up(cx),
            Cmd::Filter => self.focus_filter(window, cx),
            Cmd::SearchSubfolders | Cmd::SearchContents => {
                if let Some(scope) = crate::find::command_scope(cmd) {
                    self.focus_search(scope, window, cx);
                }
            }
            Cmd::SplitView => self.toggle_split(window, cx),
            Cmd::FocusOtherHalf => {
                if let Some(other) = self.tabs.active_partner() {
                    self.focus_half(other, window, cx);
                }
            }
            Cmd::CompareLists => self.toggle_compare(window, cx),
            Cmd::CopyDifferences(to_right) => self.copy_differences(to_right, cx),
            Cmd::EnterAddress => self.begin_address_edit(window, cx),
            Cmd::PasteAndGo => self.paste_and_go(window, cx),
            Cmd::RecentFolders => {
                let x = f32::from(window.viewport_size().width) - 340.0;
                self.open_recent_menu(point(px(x.max(0.0)), px(m_nav_bottom())), window, cx);
            }
            Cmd::ListAllTabs => self.open_tab_list(window, cx),
            Cmd::TabSessions => self.open_tab_sessions(window, cx),
            Cmd::NewWindow => {
                let path = self.tabs.active_tab().path().to_path_buf();
                self.open_new_window(&path, cx);
            }
            Cmd::OpenInNewTabGroup => {
                let folders = self.picked_folders(cx);
                self.tab_cmd(TabCmd::OpenInGroup(folders, None), window, cx);
            }
            Cmd::OpenInNewTab if self.pane_target().is_some() => {
                for folder in self.picked_folders(cx) {
                    self.open_in_new_tab(folder, cx);
                }
            }
            Cmd::Open if self.open_row(window, cx) => {}
            Cmd::Rename if self.rename_row(window, cx) => {}
            Cmd::CopyPath => self.copy_item_paths(filemar_core::copy_path::PathFormat::Full, cx),
            Cmd::CopyName => self.copy_item_paths(filemar_core::copy_path::PathFormat::Name, cx),
            Cmd::OpenInNewWindow => {
                // The selected folders each in a new window, else the shown folder.
                let mut folders = self.picked_folders(cx);
                if folders.is_empty() && self.pane_target().is_none() {
                    folders.push(std::path::PathBuf::from(self.tabs.active_tab().path()));
                }
                for folder in folders {
                    self.open_new_window(&folder, cx);
                }
            }
            Cmd::ReopenClosedWindow => cx.defer(|cx| window_list::process(cx).reopen_closed(cx)),
            Cmd::CloseWindow => self.close_window(window, cx),
            Cmd::FullScreen => self.chrome.toggle_full_screen(window),
            Cmd::FullScreenCycle => self.chrome.cycle_full_screen(window),
            Cmd::FocusNextPane => self.cycle_focus(true, window, cx),
            Cmd::FocusPreviousPane => self.cycle_focus(false, window, cx),
            Cmd::ConnectToServer => self.open_connect_server(None, window, cx),
            Cmd::DisconnectServer => self.open_disconnect(window, cx),
            Cmd::Sidebar => toggle(cx, |s| &mut s.show_sidebar),
            Cmd::StatusBar => toggle(cx, |s| &mut s.show_status_bar),
            Cmd::CommandBar => toggle(cx, |s| &mut s.show_command_bar),
            Cmd::AddToFavorites | Cmd::RemoveFromFavorites => self.favorite_selection(cmd == Cmd::AddToFavorites, cx),
            Cmd::ToggleFavorite => {
                let path = self.tabs.active_tab().path().to_string_lossy().into_owned();
                cx.update_global::<Shared, _>(|s, cx| {
                    let case = filemar_platform::current().path_case();
                    if !s.settings.favorites.remove_path(&path, case) {
                        s.settings.favorites.add(Favorite::new(&path, false), case);
                    }
                    s.save_settings(cx);
                });
            }
            // For the active tab, kept while it browses (details views regroup).
            Cmd::GroupBy(by) => {
                if let Some(list) = self.active_list() {
                    list.update(cx, |l, cx| l.set_group_by(by, cx));
                }
            }
            Cmd::ToggleTag(n) => self.toggle_tag_at(n, cx),
            Cmd::NewTag => self.open_tag_edit(None, window, cx),
            Cmd::EditTags => self.open_settings_at(Page::Navigation, Some(crate::prefs::TAGS_SECTION), window, cx),
            Cmd::CommandPalette => self.toggle_palette(super::palette::PaletteMode::Commands, window, cx),
            Cmd::QuickJump => self.toggle_palette(super::palette::PaletteMode::Jump, window, cx),
            Cmd::RecentFiles => self.toggle_palette(super::palette::PaletteMode::Files, window, cx),
            Cmd::ShowJobs => self.show_jobs(window, cx),
            Cmd::AlwaysShowMenuBar => cx.update_global::<Shared, _>(|s, cx| {
                s.settings.always_show_menu = !s.settings.always_show_menu;
                s.save_settings(cx);
            }),
            Cmd::Undo
            | Cmd::Redo
            | Cmd::Delete
            | Cmd::DeletePermanently
            | Cmd::Cut
            | Cmd::Copy
            | Cmd::Paste
            | Cmd::PasteIntoFolder
            | Cmd::ExtractHere
            | Cmd::ExtractTo
            | Cmd::CompressToZip
            | Cmd::CreateShortcut
            | Cmd::OpenWith
            | Cmd::RunAsAdmin
            | Cmd::ShowMoreOptions
            | Cmd::OpenInSystemFileManager
            | Cmd::OpenInTerminal
            | Cmd::CopyToOtherHalf
            | Cmd::MoveToOtherHalf
            | Cmd::CopyTo
            | Cmd::MoveTo
            | Cmd::FolderColor(_) => self.run_ops_command(cmd, window, cx),
            Cmd::AddToShelf
            | Cmd::ShelfCopyHere
            | Cmd::ShelfMoveHere
            | Cmd::ClearShelf
            | Cmd::ShowShelf
            | Cmd::PinShelf => self.run_shelf_command(cmd, window, cx),
            Cmd::QuickLook | Cmd::PreviewPane => {
                self.run_preview_command(cmd, cx);
            }
            Cmd::ToggleShell
            | Cmd::NewShell
            | Cmd::NewShellTab
            | Cmd::ShellsBelow
            | Cmd::RestartShell
            | Cmd::CloseShell
            | Cmd::MoveShellToTab
            | Cmd::MoveShellToFolderTab
            | Cmd::ClearScrollback
            | Cmd::RestartAsAdmin
            | Cmd::ShellAsOtherUser => self.run_shell_command(cmd, window, cx),
            Cmd::Settings => self.open_settings(Page::General, window, cx),
            Cmd::EditCustomCommands => self.open_settings(Page::Commands, window, cx),
            Cmd::CloudSettings => self.open_settings(Page::Cloud, window, cx),
            Cmd::NewSavedSearch | Cmd::EditSavedSearch | Cmd::DeleteSavedSearch => {
                self.run_saved_search_command(cmd, window, cx);
            }
            Cmd::NewSyncPair => {
                let local = self
                    .selected_single_folder(cx)
                    .or_else(|| self.active_list().map(|l| l.read(cx).folder().to_path_buf()));
                // Only a folder on this computer is a pair's local side (no virtual, server or archive folder).
                let local = local.and_then(|l| crate::archive::place(l).local_folder().map(|f| f.to_path_buf()));
                self.open_sync_pair(None, local, window, cx);
            }
            Cmd::SyncNow => {
                if let Some(id) = self.shown_sync_pair(cx) {
                    self.sync_pair_now(&id, cx);
                }
            }
            Cmd::KeyboardShortcuts => self.open_settings(Page::Shortcuts, window, cx),
            Cmd::About => self.open_settings(Page::About, window, cx),
            Cmd::CheckForUpdates => {
                Shared::get(cx).update.check_now();
                self.open_settings(Page::Updates, window, cx);
            }
            Cmd::Properties => self.item_properties(window, cx),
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
            Cmd::CompareFiles => self.compare_files(window, cx),
            Cmd::ReplaceWithHardLinks => self.replace_with_hard_links(cx),
            Cmd::RenameMultiple => self.batch_rename_selected(window, cx),
            Cmd::SelectByPattern => self.open_pattern_select(window, cx),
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
            Cmd::RenameTabGroup => TabCmd::StartRename(self.tabs.active_tab().group.clone()?),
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
    cx.update_global::<Shared, _>(|s, cx| {
        let value = field(&mut s.settings);
        *value = !*value;
        s.save_settings(cx);
    });
}
