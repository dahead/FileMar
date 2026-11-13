//! Conversion between live tabs and the session (`TabState`, `TabGroup`, the [`TabBundle`] moved between windows).

use super::{Group, Tab, Tabs, new_tab_id};
use crate::windows::TabBundle;
use filemar_core::session::{TabGroup, TabState};
use std::path::PathBuf;

/// The saved state of a tab. Fields this port does not model yet (sort, terminals) come from the restored state.
pub fn tab_state(tab: &Tab) -> TabState {
    TabState {
        path: tab.path.to_string_lossy().into_owned(),
        group_id: tab.group.clone(),
        pinned: tab.pinned,
        view: tab.view,
        history: tab.history.clone(),
        ..tab.saved.clone()
    }
}

/// A tab from its saved state; its folder is read when the tab is first shown.
pub fn tab_from_state(state: TabState) -> Tab {
    Tab {
        id: new_tab_id(),
        path: PathBuf::from(&state.path),
        history: state.history.clone(),
        group: state.group_id.clone(),
        pinned: state.pinned,
        view: state.view,
        list: None,
        pending_select: None,
        saved: TabState { history: Default::default(), ..state },
        terms: Default::default(),
        file: None,
        unsaved: Default::default(),
    }
}

impl Tabs {
    /// Tabs from a saved window or a bundle moved from another window.
    pub fn from_bundle(bundle: TabBundle) -> Tabs {
        let tabs = bundle.tabs.into_iter().filter(|t| !t.path.trim().is_empty()).map(tab_from_state).collect();
        Tabs::new(tabs, bundle.groups.into_iter().map(Group::from).collect(), bundle.active)
    }

    /// All tabs as a bundle (session saving, a window merging into another one).
    pub fn bundle(&self) -> TabBundle {
        TabBundle {
            tabs: self.tabs.iter().map(tab_state).collect(),
            groups: self.groups.iter().map(TabGroup::from).collect(),
            active: self.active,
        }
    }

    /// Removes the tabs `ids` and returns them as a bundle (moving them to another window). A group goes along
    /// with its name and color when all its tabs move – a dragged group, or a tab that is its group's only member;
    /// a tab leaving a group that keeps other tabs leaves the group. A group without tabs stays.
    pub fn take_bundle(&mut self, ids: &[u64]) -> TabBundle {
        let groups: Vec<TabGroup> = self
            .groups
            .iter()
            .filter(|g| {
                let span = self.group_span(&g.id);
                !span.is_empty() && self.tabs[span].iter().all(|t| ids.contains(&t.id))
            })
            .map(TabGroup::from)
            .collect();
        self.groups.retain(|g| !groups.iter().any(|m| m.id == g.id));
        let taken = self.take_tabs(ids);
        let mut tabs: Vec<TabState> = taken.iter().map(tab_state).collect();
        for tab in &mut tabs {
            if tab.group_id.as_ref().is_some_and(|gid| !groups.iter().any(|g| &g.id == gid)) {
                tab.group_id = None;
            }
        }
        TabBundle { tabs, groups, active: 0 }
    }

    /// Inserts the tabs of `bundle` at `at` and shows the bundle's active one (a loaded tab session shows the tab
    /// that was active when it was saved). Groups keep their id when this window has no group with that id, else
    /// the tabs join the existing group. Returns the new tabs' ids in the bundle's order.
    pub fn insert_bundle(&mut self, bundle: TabBundle, at: usize) -> Vec<u64> {
        let at = at.min(self.tabs.len());
        for group in bundle.groups {
            if self.group(&group.id).is_none() {
                let mut group = Group::from(group);
                // A group without tabs keeps its place among the inserted tabs.
                group.at = group.at.min(bundle.tabs.len()) + at;
                self.groups.push(group);
            }
        }
        let tabs: Vec<Tab> = bundle.tabs.into_iter().map(tab_from_state).collect();
        let shown = tabs.get(bundle.active).or(tabs.first()).map(|t| t.id);
        let ids = tabs.iter().map(|t| t.id).collect();
        self.tabs.splice(at..at, tabs);
        self.normalize();
        if let Some(i) = shown.and_then(|id| self.position_of(id)) {
            self.activate(i);
        }
        self.changed = true;
        ids
    }
}
