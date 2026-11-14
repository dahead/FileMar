//! Which list of this window a plugin means (API 0.5, `FmListRef` with the window already resolved by
//! `plugins/queries.rs`), and that list's state and selection for the plugin's queries.

use super::Root;
use crate::icons::Icons;
use crate::list::{Budget, FileList, TooLarge};
use filemar_plugin_api::abi::{PANE_SECOND, PANE_TAB};
use filemar_plugin_host::client::{ListInfo, NodeListInfo, SelectionInfo};
use gpui::{App, Entity};

/// A list of the window, resolved from a tab id and a `PANE_*`.
struct Target {
    /// The tab's id; for the second list the window's active tab.
    tab: u64,
    second: bool,
    /// `None`: the tab has not shown its list yet (a restored tab never activated) or is a terminal tab.
    list: Option<Entity<FileList>>,
    /// The tab's folder, for a tab without a list; empty for a terminal tab.
    folder: String,
}

impl Root {
    /// Whether tab `id` is one of this window's tabs.
    pub fn has_tab(&self, id: u64) -> bool {
        self.tabs.position_of(id).is_some()
    }

    /// The list `tab` (0: the active tab) and `pane` mean. `PANE_ACTIVE` is the second list only when that one
    /// has the focus and `tab` is the active tab (the second list belongs to the active tab's view); `PANE_SECOND`
    /// takes `tab` only as a check that it is this window's. `None`: no such tab or no second list.
    fn plugin_target(&self, tab: u64, pane: u32) -> Option<Target> {
        let active = self.tabs.active_tab();
        let t = if tab == 0 { active } else { &self.tabs.tabs[self.tabs.position_of(tab)?] };
        let second = match pane {
            PANE_SECOND => true,
            PANE_TAB => false,
            _ => t.id == active.id && self.second_has_focus(),
        };
        if second {
            let list = self.second.as_ref()?.list.clone();
            return Some(Target { tab: active.id, second, list: Some(list), folder: String::new() });
        }
        let folder = if t.terms.shell_tab { String::new() } else { t.path.to_string_lossy().into_owned() };
        let list = if t.terms.shell_tab { None } else { t.list.clone() };
        Some(Target { tab: t.id, second, list, folder })
    }

    /// Whether `target` is the list commands act on.
    fn is_active_list(&self, target: &Target) -> bool {
        target.second == self.second_has_focus() && target.tab == self.tabs.active_tab().id
    }

    /// The list entity `tab` and `pane` mean; `None` also for a tab without a list (never shown, a terminal).
    pub fn plugin_list_entity(&self, tab: u64, pane: u32) -> Option<Entity<FileList>> {
        self.plugin_target(tab, pane)?.list
    }

    /// The state of a list for a plugin; `None` when there is no such list.
    pub fn plugin_list(&self, tab: u64, pane: u32, cx: &App) -> Option<Result<ListInfo, TooLarge>> {
        let target = self.plugin_target(tab, pane)?;
        let info = match &target.list {
            Some(list) => list.read(cx).plugin_list_info(cx.try_global::<Icons>(), &mut Budget::default()),
            None => Ok(ListInfo { folder: target.folder, ..Default::default() }),
        };
        Some(info.map(|mut info| {
            (info.window, info.tab) = (self.id.clone(), target.tab);
            info.pane = if target.second { PANE_SECOND } else { PANE_TAB };
            info
        }))
    }

    /// The state of a list that shows nodes for a plugin; `None` when there is no such list, `Some(None)` when it
    /// shows files.
    pub fn plugin_node_list(&self, tab: u64, pane: u32, cx: &App) -> Option<Option<Result<NodeListInfo, TooLarge>>> {
        let target = self.plugin_target(tab, pane)?;
        let info = target.list.as_ref().and_then(|list| list.read(cx).plugin_node_list_info(&mut Budget::default()));
        Some(info.map(|info| {
            info.map(|mut info| {
                (info.window, info.tab) = (self.id.clone(), target.tab);
                info.pane = if target.second { PANE_SECOND } else { PANE_TAB };
                info
            })
        }))
    }

    /// Whether the list shows the children of a plugin's container; `None` when there is no such list.
    pub fn plugin_list_shows_nodes(&self, tab: u64, pane: u32, cx: &App) -> Option<bool> {
        let target = self.plugin_target(tab, pane)?;
        Some(target.list.as_ref().is_some_and(|list| list.read(cx).in_vfs_level()))
    }

    /// The selection of a list for a plugin (`recent`: this is the window the user works in); `None` when there
    /// is no such list.
    pub fn plugin_selection(
        &self,
        tab: u64,
        pane: u32,
        recent: bool,
        cx: &App,
    ) -> Option<Result<SelectionInfo, TooLarge>> {
        let target = self.plugin_target(tab, pane)?;
        Some(self.selection_of(target, recent, &mut Budget::default(), cx))
    }

    /// The selections of every tab's list and of the second list, in tab order; together they stay in `budget`.
    pub fn plugin_selections(
        &self,
        recent: bool,
        out: &mut Vec<SelectionInfo>,
        budget: &mut Budget,
        cx: &App,
    ) -> Result<(), TooLarge> {
        let tabs = self.tabs.tabs.iter().map(|t| (t.id, PANE_TAB));
        let second = self.second.is_some().then_some((0, PANE_SECOND));
        for (tab, pane) in tabs.chain(second) {
            if let Some(target) = self.plugin_target(tab, pane) {
                out.push(self.selection_of(target, recent, budget, cx)?);
            }
        }
        Ok(())
    }

    fn selection_of(
        &self,
        target: Target,
        recent: bool,
        budget: &mut Budget,
        cx: &App,
    ) -> Result<SelectionInfo, TooLarge> {
        let active = recent && self.is_active_list(&target);
        let mut info = match &target.list {
            Some(list) => list.read(cx).plugin_selection_info(budget)?,
            None => SelectionInfo { folder: target.folder, ..Default::default() },
        };
        (info.window, info.tab, info.active) = (self.id.clone(), target.tab, active);
        info.pane = if target.second { PANE_SECOND } else { PANE_TAB };
        Ok(info)
    }
}
