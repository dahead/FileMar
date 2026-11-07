//! State of commands for menus, the command bar and the palette: whether a command can run now
//! ([`Root::command_enabled`]) and whether a toggle or choice is on ([`Root::command_checked`], a check mark).
//! Port of the egui `command_enabled` / `command_checked`; areas ported later add their arms here.

use super::Root;
use crate::commands::Cmd;
use crate::shared::Shared;
use gpui::{App, Window};

impl Root {
    pub fn command_enabled(&self, cmd: Cmd, cx: &App) -> bool {
        let tab = self.tabs.active_tab();
        let n = self.tabs.tabs.len();
        match cmd {
            Cmd::Back => !tab.history.back.is_empty(),
            Cmd::Forward => !tab.history.forward.is_empty(),
            Cmd::ParentFolder => filemar_core::virtual_folder::parent(&tab.path, true).is_some(),
            Cmd::ReopenClosedWindow => !Shared::get(cx).session.closed_windows.is_empty(),
            Cmd::MoveTabToNewWindow | Cmd::CloseOtherTabs => n > 1,
            Cmd::CloseTabsToRight => self.tabs.active + 1 < n,
            Cmd::NextTab | Cmd::PreviousTab => n > 1,
            Cmd::SwitchTab(k) => k == 9 || (k as usize) <= n,
            _ => {
                let Some(list) = self.active_list() else { return true };
                let list = list.read(cx);
                let selected = list.selected_count();
                match cmd {
                    Cmd::Rename | Cmd::Delete | Cmd::DeletePermanently | Cmd::Cut | Cmd::Copy | Cmd::Open => {
                        selected > 0
                    }
                    Cmd::RenameMultiple => selected > 1,
                    Cmd::CompressToZip | Cmd::CreateShortcut => selected > 0,
                    _ => true,
                }
            }
        }
    }

    /// `Some(state)` for toggles and choices, shown as a check mark.
    pub fn command_checked(&self, cmd: Cmd, window: &Window, cx: &App) -> Option<bool> {
        let s = &Shared::get(cx).settings;
        match cmd {
            Cmd::AlwaysShowMenuBar => Some(s.always_show_menu),
            Cmd::FullScreen => Some(window.is_fullscreen()),
            Cmd::Theme(theme) => Some(s.theme == theme),
            Cmd::HiddenItems => Some(s.show_hidden),
            Cmd::ShowThumbnails => Some(s.show_thumbnails),
            Cmd::Sidebar => Some(s.show_sidebar),
            Cmd::StatusBar => Some(s.show_status_bar),
            Cmd::PreviewPane => Some(s.show_preview),
            Cmd::ToggleFavorite => {
                let path = self.tabs.active_tab().path.to_string_lossy();
                let case = Shared::get(cx).platform.path_case();
                Some(s.favorites.iter().any(|f| case.eq(f, &path)))
            }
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
}
