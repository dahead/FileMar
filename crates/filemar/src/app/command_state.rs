//! State of commands for menus, the command bar and the palette: whether a command can run now
//! ([`Root::command_enabled`]) and whether a toggle or choice is on ([`Root::command_checked`], a check mark).

use super::Root;
use crate::commands::Cmd;
use crate::shared::Shared;
use filemar_core::places::Favorites as _;
use gpui::{App, Window};

impl Root {
    pub fn command_enabled(&self, cmd: Cmd, cx: &App) -> bool {
        // An item command started from the navigation pane acts on its row, whatever the tab shows.
        if let Some(on) = self.pane_target().and_then(|row| self.row_command_enabled(cmd, row, cx)) {
            return on;
        }
        if let Some(on) = self
            .listless_command_enabled(cmd)
            .or_else(|| self.shell_command_enabled(cmd))
            .or_else(|| self.trash_command_enabled(cmd, cx))
            .or_else(|| self.preview_command_enabled(cmd, cx))
            .or_else(|| self.shelf_command_enabled(cmd, cx))
            .or_else(|| self.list_command_enabled(cmd, cx))
            .or_else(|| self.compare_command_enabled(cmd, cx))
            .or_else(|| self.saved_search_command_enabled(cmd, cx))
        {
            return on;
        }
        let tab = self.tabs.active_tab();
        let n = self.tabs.tabs.len();
        match cmd {
            Cmd::Back => !tab.history.back.is_empty(),
            Cmd::Forward => !tab.history.forward.is_empty(),
            Cmd::ParentFolder => filemar_core::virtual_folder::parent(tab.path(), true).is_some(),
            Cmd::ReopenClosedTab => self.tabs.can_reopen(),
            Cmd::FocusOtherHalf => self.tabs.active_partner().is_some(),
            Cmd::RemoveTabFromGroup | Cmd::RenameTabGroup => tab.group.is_some(),
            Cmd::ReopenClosedWindow => !Shared::get(cx).session.closed_windows.is_empty(),
            Cmd::MoveTabToNewWindow | Cmd::CloseOtherTabs => n > 1,
            Cmd::CloseTabsToRight => self.tabs.active + 1 < n,
            Cmd::NextTab | Cmd::PreviousTab => n > 1,
            Cmd::SwitchTab(k) => k == 9 || (k as usize) <= n,
            Cmd::NewSyncPair => self.rsync_found(cx),
            Cmd::SyncNow => {
                self.rsync_found(cx) && self.shown_sync_pair(cx).is_some_and(|id| !crate::sync::is_running(&id))
            }
            Cmd::Undo => self.can_undo(),
            Cmd::Redo => self.can_redo(),
            // Item and folder commands while no list is shown (a list answers them in `list_command_enabled`).
            Cmd::Rename
            | Cmd::Delete
            | Cmd::DeletePermanently
            | Cmd::Cut
            | Cmd::Copy
            | Cmd::Paste
            | Cmd::PasteIntoFolder
            | Cmd::NewFolder
            | Cmd::NewTextDocument
            | Cmd::FolderColor(_)
            | Cmd::ExtractHere
            | Cmd::ExtractTo
            | Cmd::RunAsAdmin
            | Cmd::OpenWith
            | Cmd::OpenInSystemFileManager
            | Cmd::OpenInTerminal
            | Cmd::ShowMoreOptions
            | Cmd::CompressToZip
            | Cmd::CreateShortcut
            | Cmd::Open
            | Cmd::CopyTo
            | Cmd::MoveTo
            | Cmd::CopyToOtherHalf
            | Cmd::MoveToOtherHalf
            | Cmd::OpenInNewTab
            | Cmd::OpenInNewTabGroup => false,
            _ => true,
        }
    }

    /// While the active tab shows no file list (the jobs view, a shell tab): `Some(false)` for what needs a folder
    /// or items (new items, the items' commands, clipboard, selection, views, zoom, sorting, filter and search,
    /// the trash, the tools working on the folder, favorites, refresh).
    fn listless_command_enabled(&self, cmd: Cmd) -> Option<bool> {
        use crate::commands::{Command, Menu};
        if !self.tabs.active_tab().is_jobs() && self.tabs.active_list().is_some() {
            return None;
        }
        let c = Command::get(cmd);
        let off = match (c.menu, c.group) {
            (Menu::File, 0) => matches!(cmd, Cmd::NewFolder | Cmd::NewTextDocument | Cmd::CreateShortcut),
            (Menu::File, 1..=3) => cmd != Cmd::RestartAsAdmin,
            (Menu::Edit, 1..=4) => cmd != Cmd::ClearShelf,
            (Menu::View, 0 | 3 | 4) | (Menu::Go, 2) | (Menu::Favorites, _) => true,
            _ => matches!(cmd, Cmd::Refresh | Cmd::ParentFolder | Cmd::OpenTrash | Cmd::DiskUsage | Cmd::CompareFiles),
        };
        off.then_some(false)
    }

    /// `Some(state)` for toggles and choices, shown as a check mark.
    pub fn command_checked(&self, cmd: Cmd, window: &Window, cx: &App) -> Option<bool> {
        if let Some(on) = self
            .shell_command_checked(cmd, cx)
            .or_else(|| self.preview_command_checked(cmd, cx))
            .or_else(|| self.shelf_command_checked(cmd, cx))
            .or_else(|| self.list_command_checked(cmd, cx))
        {
            return Some(on);
        }
        let s = &Shared::get(cx).settings;
        match cmd {
            Cmd::AlwaysShowMenuBar => Some(s.always_show_menu),
            Cmd::FullScreen => Some(window.is_fullscreen()),
            Cmd::FullScreenCycle => Some(self.chrome.tab_only),
            Cmd::PinTab => Some(self.tabs.active_tab().pinned),
            Cmd::HiddenItems => Some(s.show_hidden),
            Cmd::ShowThumbnails => Some(s.show_thumbnails),
            Cmd::Sidebar => Some(s.show_sidebar),
            Cmd::StatusBar => Some(s.show_status_bar),
            Cmd::CommandBar => Some(s.show_command_bar),
            Cmd::PreviewPane => Some(s.show_preview),
            Cmd::ToggleFavorite => {
                let path = self.tabs.active_tab().path().to_string_lossy();
                let case = Shared::get(cx).platform.path_case();
                Some(s.favorites.contains_path(&path, case))
            }
            Cmd::SortBy(key) => Some(self.active_sort(cx).key == key),
            Cmd::GroupBy(by) => Some(self.active_group_by(cx) == by),
            Cmd::SortDescending(descending) => Some(self.active_sort(cx).descending == descending),
            Cmd::SwitchTab(k) => Some(if k == 9 {
                self.tabs.active + 1 == self.tabs.tabs.len()
            } else {
                self.tabs.active + 1 == k as usize
            }),
            _ => None,
        }
    }
}
