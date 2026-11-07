//! What the commands do (the registry in `crate::commands` only describes them). Commands whose UI is not ported
//! yet do nothing; each port stage adds its arms here.

use super::Root;
use crate::commands::Cmd;
use crate::prefs::Page;
use crate::shared::Shared;
use gpui::{BorrowAppContext as _, Context, Window};

impl Root {
    pub fn run_command(&mut self, cmd: Cmd, window: &mut Window, cx: &mut Context<Self>) {
        let list = self.active_list();
        match cmd {
            Cmd::NewTab => {
                let path = self.tabs.active_tab().path.clone();
                let at = self.tabs.open(path, None, true);
                self.activate_tab(at, window, cx);
            }
            Cmd::CloseTab => {
                if self.tabs.close(self.tabs.active) {
                    self.activate_tab(self.tabs.active, window, cx);
                } else {
                    window.remove_window();
                }
            }
            Cmd::NextTab | Cmd::PreviousTab => {
                self.tabs.cycle(cmd == Cmd::NextTab);
                self.activate_tab(self.tabs.active, window, cx);
            }
            Cmd::SwitchTab(n) => {
                let index = if n >= 9 { self.tabs.tabs.len() - 1 } else { usize::from(n).saturating_sub(1) };
                self.activate_tab(index.min(self.tabs.tabs.len() - 1), window, cx);
            }
            Cmd::Back | Cmd::Forward => self.history_step(cmd == Cmd::Back, cx),
            Cmd::ParentFolder => {
                if let Some(list) = list {
                    list.update(cx, |l, cx| l.go_up(cx));
                }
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
            Cmd::Settings => self.open_settings(Page::General, window, cx),
            Cmd::EditCustomCommands => self.open_settings(Page::Commands, window, cx),
            Cmd::KeyboardShortcuts => self.open_settings(Page::Shortcuts, window, cx),
            Cmd::About => self.open_settings(Page::About, window, cx),
            // INTEGRATION: start an update check here (`shared.update.check_now()` in the egui app).
            Cmd::CheckForUpdates => self.open_settings(Page::Updates, window, cx),
            Cmd::TabSessions => self.open_tab_sessions(window, cx),
            // INTEGRATION: the selected items (`selected_paths()`), the shown folder only while nothing is selected.
            Cmd::Properties => {
                if let Some(list) = list {
                    let folder = list.read(cx).folder().to_path_buf();
                    self.open_properties(vec![folder], None, window, cx);
                }
            }
            // INTEGRATION: a single selected folder takes the place of the shown one.
            Cmd::DiskUsage => {
                if let Some(list) = list {
                    let folder = list.read(cx).folder().to_path_buf();
                    self.open_disk_usage(folder, window, cx);
                }
            }
            // INTEGRATION: `list.rename_sources()` (the selection); until the list has it, all items of the folder.
            Cmd::RenameMultiple => self.batch_rename_shown_folder(window, cx),
            Cmd::CloseWindow => window.remove_window(),
            Cmd::Exit => cx.quit(),
            _ => {}
        }
        cx.notify();
    }

    /// Back (`true`) or forward in the active tab's history.
    fn history_step(&mut self, back: bool, cx: &mut Context<Self>) {
        let tab = self.tabs.active_tab_mut();
        let current = tab.path.to_string_lossy().into_owned();
        let target = if back { tab.history.go_back(&current) } else { tab.history.go_forward(&current) };
        let (Some(target), Some(list)) = (target, tab.list.clone()) else { return };
        list.update(cx, |l, cx| l.show_folder(target.into(), cx));
    }
}
