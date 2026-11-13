//! A plugin's actions on this window's tabs and lists (API 0.5 `tab_action`, resolved by `plugins/act_tabs.rs`),
//! running one of filemar's commands, and typing into a tab's terminal. Each answers with its real outcome.

use super::Root;
use crate::commands::Cmd;
use crate::list::search::Scope;
use crate::tabs::bar::chip_key;
use crate::tabs::menu::TabCmd;
use filemar_core::listing::group::GroupBy;
use filemar_core::listing::sort::SortOrder;
use filemar_core::settings::ViewMode;
use filemar_plugin_host::client::Reply;
use gpui::{Context, Window};

/// What a plugin changes on a tab (the first kinds) or on one of its lists.
#[derive(Clone, Debug, PartialEq)]
pub enum TabChange {
    Activate,
    Close,
    Pin(bool),
    /// Into the group with this id ([`chip_key`] of the group's id).
    ToGroup(u64),
    /// Into a new group with this name.
    NewGroup(String),
    Ungroup,
    RenameGroup(u64, String),
    View(ViewMode),
    /// The built-in order, or a plugin column (settings key) in its direction.
    Sort(SortOrder, Option<String>),
    /// A built-in grouping, or a plugin column (settings key; empty: none).
    Group(GroupBy, String),
    Filter(String),
}

impl Root {
    /// Applies `change` to tab `tab` (0: the active one) and, for the list changes, its list `pane` (`PANE_*`).
    /// `NOT_FOUND` for an unknown tab or group, or a tab without a list for the list changes.
    pub fn plugin_tab_change(
        &mut self,
        tab: u64,
        pane: u32,
        change: TabChange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Reply {
        let index = if tab == 0 { Some(self.tabs.active) } else { self.tabs.position_of(tab) };
        let Some(index) = index else { return Reply::NOT_FOUND };
        let group_id =
            |root: &Root, key: u64| root.tabs.groups.iter().find(|g| chip_key(&g.id) == key).map(|g| g.id.clone());
        let mut value = 0;
        match change {
            TabChange::Activate => self.tab_cmd(TabCmd::Activate(self.tabs.tabs[index].id), window, cx),
            TabChange::Close => self.tab_cmd(TabCmd::Close(self.tabs.tabs[index].id), window, cx),
            TabChange::Pin(pinned) => self.tabs.set_pinned(index, pinned),
            TabChange::ToGroup(key) => {
                let Some(id) = group_id(self, key) else { return Reply::NOT_FOUND };
                self.tabs.add_to_group(index, &id);
            }
            TabChange::NewGroup(name) => {
                let Some(id) = self.tabs.add_to_new_group(index) else { return Reply::NOT_FOUND };
                self.tabs.rename_group(&id, &name);
                value = chip_key(&id);
            }
            TabChange::Ungroup => self.tabs.remove_from_group(index),
            TabChange::RenameGroup(key, name) => {
                let Some(id) = group_id(self, key) else { return Reply::NOT_FOUND };
                self.tabs.rename_group(&id, &name);
            }
            list_change => {
                let tab = self.tabs.tabs[index].id;
                let Some(list) = self.plugin_list_entity(tab, pane) else { return Reply::NOT_FOUND };
                list.update(cx, |l, cx| match list_change {
                    TabChange::View(mode) => l.set_mode(mode, cx),
                    TabChange::Sort(sort, column) => l.sort_for_plugin(sort, column, cx),
                    TabChange::Group(by, column) => l.set_own_grouping(by, column, cx),
                    TabChange::Filter(text) => l.find_for_plugin(Scope::Folder, &text, cx),
                    _ => {}
                });
            }
        }
        cx.notify();
        Reply::ok(value)
    }

    /// Runs `cmd` like its shortcut: `FAILED` while a dialog or another overlay is open, `UNSUPPORTED` while the
    /// command is disabled.
    pub fn plugin_run_command(&mut self, cmd: Cmd, window: &mut Window, cx: &mut Context<Self>) -> Reply {
        if self.chrome.overlay.is_some() || self.has_dialog() {
            return Reply::FAILED;
        }
        if !self.command_enabled(cmd, cx) {
            return Reply::UNSUPPORTED;
        }
        self.run_command(cmd, window, cx);
        Reply::ok(0)
    }

    /// Types `text` into the active terminal of tab `tab` (0: the active one): `NOT_FOUND` without one, `FAILED`
    /// while its shell has not started or has ended.
    pub fn plugin_terminal_send(&mut self, tab: u64, text: String, cx: &mut Context<Self>) -> Reply {
        let index = if tab == 0 { Some(self.tabs.active) } else { self.tabs.position_of(tab) };
        let Some(session) = index.and_then(|i| self.tabs.tabs[i].terms.active_session().cloned()) else {
            return Reply::NOT_FOUND;
        };
        session.update(cx, |s, _| {
            if !s.started() || s.exited() {
                return Reply::FAILED;
            }
            s.write(text.into_bytes());
            Reply::ok(0)
        })
    }
}
