//! This window as the other windows see it: its entry in [`Shared::windows`] (group menus and the settings page list
//! the groups of every window), and the tab commands other windows send to it.

use super::{App, Shared, WindowInfo};
use crate::tabs::menu::{self, TabCmd};

impl App {
    /// Refreshes this window's entry when its tabs, groups or title `changed` (or it has none yet).
    pub(super) fn publish_window_info(&mut self, shared: &mut Shared, changed: bool) {
        let at = shared.windows.iter().position(|w| w.id == self.id);
        if !changed && at.is_some() {
            return;
        }
        let info = WindowInfo {
            id: self.id.clone(),
            title: self.tabs.active_tab().title().into_owned(),
            tabs: self.tabs.tabs.len(),
            groups: self.tabs.group_infos(),
        };
        match at {
            Some(i) if shared.windows[i] == info => {}
            Some(i) => shared.windows[i] = info,
            None => shared.windows.push(info),
        }
    }

    /// The window's title as other processes list it: the active tab's title.
    pub fn window_title(&self) -> String {
        self.tabs.active_tab().title().into_owned()
    }

    /// A tab command from another window, applied like this window's own (its results follow after the next frame).
    pub fn apply_tab_cmd(&mut self, cmd: TabCmd) {
        menu::apply(&mut self.tabs, cmd, &mut self.bar_actions);
    }
}
