//! State of commands for menus, the command bar and the palette: whether a command can run now
//! ([`Root::command_enabled`]) and whether a toggle or choice is on ([`Root::command_checked`], a check mark).

use super::Root;
use crate::commands::Cmd;
use crate::shared::Shared;
use gpui::{App, Window};

impl Root {
    pub fn command_enabled(&self, cmd: Cmd, cx: &App) -> bool {
        // In a plugin's level: only what it offers; what its plugin took over, by the selection.
        if !self.command_offered(cmd, cx) {
            return false;
        }
        if let Some(on) = self.takeover_enabled(cmd, cx) {
            return on;
        }
        if let Some(on) = self
            .shell_command_enabled(cmd)
            .or_else(|| self.file_command_enabled(cmd, cx))
            .or_else(|| self.trash_command_enabled(cmd, cx))
            .or_else(|| self.preview_command_enabled(cmd, cx))
            .or_else(|| self.node_command_enabled(cmd, cx))
            .or_else(|| self.list_command_enabled(cmd, cx))
        {
            return on;
        }
        let tab = self.tabs.active_tab();
        let n = self.tabs.tabs.len();
        if let (Some(second), true) = (&self.second, self.second_has_focus()) {
            match cmd {
                Cmd::Back => return !second.history.back.is_empty(),
                Cmd::Forward => return !second.history.forward.is_empty(),
                Cmd::ParentFolder => {
                    return filemar_core::virtual_folder::parent(second.list.read(cx).folder(), true).is_some();
                }
                _ => {}
            }
        }
        match cmd {
            Cmd::Back => !tab.history.back.is_empty(),
            Cmd::Forward => !tab.history.forward.is_empty(),
            Cmd::ParentFolder => filemar_core::virtual_folder::parent(&tab.path, true).is_some(),
            Cmd::ReopenClosedTab => self.tabs.can_reopen(),
            Cmd::RemoveTabFromGroup => tab.group.is_some(),
            Cmd::ReopenClosedWindow => !Shared::get(cx).session.closed_windows.is_empty(),
            Cmd::MoveTabToNewWindow | Cmd::CloseOtherTabs => n > 1,
            Cmd::CloseTabsToRight => self.tabs.active + 1 < n,
            Cmd::NextTab | Cmd::PreviousTab => n > 1,
            Cmd::SwitchTab(k) => k == 9 || (k as usize) <= n,
            _ => self.ops_command_enabled(cmd, cx),
        }
    }

    /// `Some(state)` for toggles and choices, shown as a check mark.
    pub fn command_checked(&self, cmd: Cmd, window: &Window, cx: &App) -> Option<bool> {
        if let Some(on) = self
            .shell_command_checked(cmd, cx)
            .or_else(|| self.file_command_checked(cmd, cx))
            .or_else(|| self.preview_command_checked(cmd, cx))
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
            Cmd::Theme(theme) => Some(s.theme == theme),
            Cmd::HiddenItems => Some(s.show_hidden),
            Cmd::ShowThumbnails => Some(s.show_thumbnails),
            Cmd::Sidebar => Some(s.show_sidebar),
            Cmd::StatusBar => Some(s.show_status_bar),
            Cmd::CommandBar => Some(s.show_command_bar),
            Cmd::PreviewPane => Some(s.show_preview),
            Cmd::ToggleFavorite if self.container_is_favorite(cx).is_some() => self.container_is_favorite(cx),
            Cmd::ToggleFavorite => {
                let path = self.tabs.active_tab().path.to_string_lossy();
                let case = Shared::get(cx).platform.path_case();
                Some(s.favorites.iter().any(|f| case.eq(f, &path)))
            }
            Cmd::SortBy(_) => self.list_command_checked(cmd, cx),
            Cmd::GroupBy(by) => Some(match self.active_list() {
                Some(list) => list.read(cx).grouping() == (by, ""),
                None => s.group_by_plugin.is_empty() && s.group_by == by,
            }),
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
