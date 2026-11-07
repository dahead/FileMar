//! What the commands do (the registry in `crate::commands` only describes them). Commands whose UI is not ported
//! yet do nothing; each port stage adds its arms here.

use super::Root;
use crate::commands::Cmd;
use crate::shared::Shared;
use gpui::{BorrowAppContext as _, Context, Window};

impl Root {
    pub fn run_command(&mut self, cmd: Cmd, window: &mut Window, cx: &mut Context<Self>) {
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
            Cmd::Theme(theme) => cx.update_global::<Shared, _>(|s, _| {
                s.settings.theme = theme;
                s.save_settings();
            }),
            Cmd::CloseWindow => window.remove_window(),
            Cmd::Exit => cx.quit(),
            _ => self.run_list_command(cmd, window, cx),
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
