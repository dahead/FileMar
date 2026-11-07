//! What the commands do (the registry in `crate::commands` only describes them). Commands whose UI is not ported
//! yet do nothing; each port stage adds its arms here.

use super::Root;
use crate::commands::Cmd;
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
        if let Some(tab_cmd) = self.tab_command(cmd) {
            self.tab_cmd(tab_cmd, window, cx);
            cx.notify();
            return;
        }
        let list = self.active_list();
        match cmd {
            Cmd::Back => self.history_jump(true, 1, cx),
            Cmd::Forward => self.history_jump(false, 1, cx),
            Cmd::ParentFolder => self.go_up(cx),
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
                // The selected folders come with the file list port; until then the shown folder.
                let path = self.tabs.active_tab().path.clone();
                self.open_new_window(&path, cx);
            }
            Cmd::ReopenClosedWindow => cx.defer(windows::reopen_closed),
            Cmd::CloseWindow => self.close_window(window, cx),
            Cmd::FullScreen => self.toggle_full_screen(window),
            Cmd::FullScreenCycle => self.cycle_full_screen(window),
            Cmd::FocusNextPane | Cmd::FocusPreviousPane => {
                if self.chrome.sidebar_focus.is_focused(window) {
                    self.chrome.sidebar.focus = None;
                    self.focus_list(window, cx);
                } else {
                    self.focus_sidebar(window, cx);
                }
            }
            Cmd::Sidebar => toggle(cx, |s| &mut s.show_sidebar),
            Cmd::StatusBar => toggle(cx, |s| &mut s.show_status_bar),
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
            Cmd::Refresh => {
                if let Some(list) = list {
                    list.update(cx, |l, cx| l.refresh(cx));
                }
            }
            Cmd::HiddenItems => {
                let show = cx.update_global::<Shared, _>(|s, _| {
                    s.settings.show_hidden = !s.settings.show_hidden;
                    s.save_settings();
                    s.settings.show_hidden
                });
                for list in self.tabs.tabs.iter().filter_map(|t| t.list.clone()) {
                    list.update(cx, |l, cx| l.set_show_hidden(show, cx));
                }
            }
            Cmd::Theme(theme) => cx.update_global::<Shared, _>(|s, _| {
                s.settings.theme = theme;
                s.save_settings();
            }),
            Cmd::SortBy(key) => {
                if let Some(list) = list {
                    list.update(cx, |l, cx| {
                        let order = filemar_core::listing::sort::SortOrder { key, descending: key.starts_descending() };
                        l.set_sort(order, cx)
                    });
                }
            }
            Cmd::SelectAll => {
                if let Some(list) = list {
                    list.update(cx, |l, cx| l.select_all(cx));
                }
            }
            Cmd::InvertSelection => {
                if let Some(list) = list {
                    list.update(cx, |l, cx| l.invert_selection(cx));
                }
            }
            Cmd::Open => {
                if let Some(list) = list {
                    list.update(cx, |l, cx| l.open_cursor(cx));
                }
            }
            Cmd::Exit => cx.quit(),
            _ => {}
        }
        cx.notify();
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

    /// Whether `cmd` can run in the current state (tab, window and navigation commands; the rest are enabled).
    pub fn command_enabled(&self, cmd: Cmd, cx: &gpui::App) -> bool {
        let tab = self.tabs.active_tab();
        let n = self.tabs.tabs.len();
        match cmd {
            Cmd::Back => !tab.history.back.is_empty(),
            Cmd::Forward => !tab.history.forward.is_empty(),
            Cmd::ParentFolder => filemar_core::virtual_folder::parent(&tab.path, true).is_some(),
            Cmd::ReopenClosedTab => self.tabs.can_reopen(),
            Cmd::ReopenClosedWindow => !Shared::get(cx).session.closed_windows.is_empty(),
            Cmd::MoveTabToNewWindow | Cmd::CloseOtherTabs => n > 1,
            Cmd::CloseTabsToRight => self.tabs.active + 1 < n,
            Cmd::RemoveTabFromGroup => tab.group.is_some(),
            Cmd::NextTab | Cmd::PreviousTab => n > 1,
            Cmd::SwitchTab(k) => k == 9 || (k as usize) <= n,
            _ => true,
        }
    }

    /// `Some(state)` for the toggles of this stage, shown as a check mark (menus, palette).
    pub fn command_checked(&self, cmd: Cmd, window: &Window, cx: &gpui::App) -> Option<bool> {
        let s = &Shared::get(cx).settings;
        match cmd {
            Cmd::FullScreen => Some(window.is_fullscreen()),
            Cmd::FullScreenCycle => Some(self.chrome.tab_only),
            Cmd::Sidebar => Some(s.show_sidebar),
            Cmd::StatusBar => Some(s.show_status_bar),
            Cmd::PinTab => Some(self.tabs.active_tab().pinned),
            Cmd::ToggleFavorite => {
                let path = self.tabs.active_tab().path.to_string_lossy();
                let case = Shared::get(cx).platform.path_case();
                Some(s.favorites.iter().any(|f| case.eq(f, &path)))
            }
            Cmd::SwitchTab(k) => Some(if k == 9 {
                self.tabs.active + 1 == self.tabs.tabs.len()
            } else {
                self.tabs.active + 1 == k as usize
            }),
            _ => None,
        }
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
