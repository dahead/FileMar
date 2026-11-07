//! Conversion between live tabs and the session (`TabState`, `TabGroup`, the [`TabBundle`] moved between windows).

use super::{Group, Tab, Tabs, new_tab_id};
use crate::app::TabBundle;
use crate::terminal::tab::TabTerminals;
use filemar_core::session::{TabGroup, TabState};
use std::path::PathBuf;

/// The saved state of a tab.
pub fn tab_state(tab: &Tab) -> TabState {
    let mut state = TabState {
        path: tab.path.to_string_lossy().into_owned(),
        group_id: tab.group.clone(),
        pinned: tab.pinned,
        view: tab.list.as_ref().map(|l| l.mode()).or(tab.view),
        history: tab.history.clone(),
        ..Default::default()
    };
    tab.terms.save(&mut state);
    state
}

/// The state of a tab leaving the window: its running shells are parked for the window that receives it.
fn moving_state(tab: &mut Tab) -> TabState {
    let mut state = tab_state(tab);
    tab.terms.park(&mut state);
    state
}

/// A tab from its saved state; its folder is read when the tab is first shown.
pub fn tab_from_state(state: TabState) -> Tab {
    let terms = TabTerminals::restore(&state);
    Tab {
        terms,
        id: new_tab_id(),
        path: PathBuf::from(state.path),
        history: state.history,
        group: state.group_id,
        pinned: state.pinned,
        view: state.view,
        list: None,
        pending_select: None,
    }
}

impl Tabs {
    /// Tabs from a saved window or a bundle moved from another window.
    pub fn from_bundle(bundle: TabBundle) -> Tabs {
        let tabs = bundle.tabs.into_iter().filter(|t| !t.path.trim().is_empty()).map(tab_from_state).collect();
        Tabs::new(tabs, bundle.groups.into_iter().map(Group::from).collect(), bundle.active)
    }

    /// All tabs as a bundle moving to another window: running shells are parked for it.
    pub fn take_all(&mut self) -> TabBundle {
        TabBundle {
            tabs: self.tabs.iter_mut().map(moving_state).collect(),
            groups: self.groups.iter().map(TabGroup::from).collect(),
            active: self.active,
        }
    }

    /// All tabs as a bundle (session saving).
    pub fn bundle(&self) -> TabBundle {
        TabBundle {
            tabs: self.tabs.iter().map(tab_state).collect(),
            groups: self.groups.iter().map(TabGroup::from).collect(),
            active: self.active,
        }
    }

    /// Removes the tabs `ids` and returns them as a bundle (moving them to another window). A group goes along
    /// with its name and color when all its tabs move – a dragged group, or a tab that is its group's only member;
    /// a tab leaving a group that keeps other tabs leaves the group.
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
        let mut taken = self.take_tabs(ids);
        let mut tabs: Vec<TabState> = taken.iter_mut().map(moving_state).collect();
        for tab in &mut tabs {
            if tab.group_id.as_ref().is_some_and(|gid| !groups.iter().any(|g| &g.id == gid)) {
                tab.group_id = None;
            }
        }
        TabBundle { tabs, groups, active: 0 }
    }

    /// Inserts the tabs of `bundle` at `at` and shows the bundle's active one (a loaded tab session shows the tab
    /// that was active when it was saved). Groups keep their id when this window has no group with that id, else
    /// the tabs join the existing group.
    pub fn insert_bundle(&mut self, bundle: TabBundle, at: usize) {
        for group in bundle.groups {
            if self.group(&group.id).is_none() {
                self.groups.push(group.into());
            }
        }
        let at = at.min(self.tabs.len());
        let tabs: Vec<Tab> = bundle.tabs.into_iter().map(tab_from_state).collect();
        let shown = tabs.get(bundle.active).or(tabs.first()).map(|t| t.id);
        self.tabs.splice(at..at, tabs);
        self.normalize();
        if let Some(i) = shown.and_then(|id| self.position_of(id)) {
            self.activate(i);
        }
        self.changed = true;
    }
}
