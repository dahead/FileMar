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
            Cmd::CommandPalette => self.toggle_palette(super::palette::PaletteMode::Commands, window, cx),
            Cmd::QuickJump => self.toggle_palette(super::palette::PaletteMode::Jump, window, cx),
            Cmd::RecentFiles => self.toggle_palette(super::palette::PaletteMode::Files, window, cx),
            Cmd::AlwaysShowMenuBar => cx.update_global::<Shared, _>(|s, _| {
                s.settings.always_show_menu = !s.settings.always_show_menu;
                s.save_settings();
            }),
            Cmd::Undo
            | Cmd::Delete
            | Cmd::DeletePermanently
            | Cmd::ShowFileOperations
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
            Cmd::TabSessions => self.open_tab_sessions(window, cx),
            // The selected items; the shown folder while nothing is selected.
            Cmd::Properties => {
                if let Some(list) = list {
                    let list = list.read(cx);
                    let mut paths = list.selected_paths();
                    if paths.is_empty() {
                        paths.push(list.folder().to_path_buf());
                    }
                    self.open_properties(paths, None, window, cx);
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
