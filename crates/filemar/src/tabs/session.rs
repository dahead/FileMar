//! Conversion between live tabs and the session (`TabState`, `TabGroup`, the [`TabBundle`] moved between windows).

use super::{Group, Tab, Tabs, new_tab_id};
use crate::window_list::TabBundle;
use filemar_core::session::{TabGroup, TabState};
use std::path::PathBuf;

/// The saved state of a tab. Fields this port does not model yet (terminals) come from the restored state.
pub(crate) fn tab_state(tab: &Tab) -> TabState {
    TabState {
        path: tab.path().to_string_lossy().into_owned(),
        group_id: tab.group.clone(),
        pinned: tab.pinned,
        history: tab.history.clone(),
        split: false,
        split_ratio: tab.split_ratio,
        compare_here: tab.place.kind().compare_job().is_some(),
        ..tab.saved.clone()
    }
}

/// The saved states of `tabs` in order; a split view is saved as its left half marked `split` (only when its
/// right half is the next tab of `tabs`).
pub(crate) fn tab_states<'a>(tabs: impl IntoIterator<Item = &'a Tab>) -> Vec<TabState> {
    let tabs: Vec<&Tab> = tabs.into_iter().collect();
    let mut states: Vec<TabState> = tabs.iter().map(|t| tab_state(t)).collect();
    for (i, pair) in tabs.windows(2).enumerate() {
        states[i].split = pair[0].split == Some(pair[1].id) && pair[1].split == Some(pair[0].id);
    }
    states
}

/// Tabs from saved states, with their split views paired again, and the index of the active one (`active` among
/// `states`). Tabs with an empty folder are left out: a split view loses its pairing with such a half, and when the
/// active tab is one of them, the next tab kept (else the one before) is active.
pub(crate) fn tabs_from_states(states: Vec<TabState>, active: usize) -> (Vec<Tab>, usize) {
    let mut tabs: Vec<Tab> = states.into_iter().map(tab_from_state).collect();
    for i in 1..tabs.len() {
        if tabs[i - 1].saved.split {
            let (a, b) = (tabs[i - 1].id, tabs[i].id);
            tabs[i - 1].split = Some(b);
            tabs[i].split = Some(a);
        }
    }
    for tab in &mut tabs {
        tab.saved.split = false;
    }
    // A compare view is kept only on a move within this process while its result lives (in memory with its job, or
    // held by the moving bundle); one read from disk or from another process is dropped.
    for tab in &mut tabs {
        if let Some(id) = tab.place.kind().compare_job().filter(|_| tab.saved.compare_here) {
            tab.compared = crate::compared::get(id);
        }
    }
    let gone_result = |t: &Tab| t.place.kind().compare_job().is_some() && t.compared.is_none();
    let empty = |t: &Tab| t.path().to_string_lossy().trim().is_empty() || gone_result(t);
    let active = active.min(tabs.len().saturating_sub(1));
    let kept_before = tabs.iter().take(active).filter(|t| !empty(t)).count();
    let dropped: Vec<u64> = tabs.iter().filter(|t| empty(t)).map(|t| t.id).collect();
    tabs.retain(|t| !empty(t));
    for tab in &mut tabs {
        if tab.split.is_some_and(|other| dropped.contains(&other)) {
            tab.split = None;
        }
    }
    let active = kept_before.min(tabs.len().saturating_sub(1));
    (tabs, active)
}

/// A tab from its saved state; its folder is read when the tab is first shown.
pub(crate) fn tab_from_state(state: TabState) -> Tab {
    Tab {
        id: new_tab_id(),
        place: crate::archive::place(PathBuf::from(&state.path)),
        history: state.history.clone(),
        group: state.group_id.clone(),
        pinned: state.pinned,
        list: None,
        jobs: None,
        compared: None,
        split: None,
        split_ratio: if state.split_ratio > 0.0 { state.split_ratio } else { filemar_core::session::SPLIT_RATIO },
        pending_select: None,
        saved: TabState { history: Default::default(), ..state },
        terms: Default::default(),
    }
}

/// The results of the compare views among `tabs`: the bundle holds them while the tabs move (the views that held
/// them go with the tabs they leave).
fn compare_results(tabs: &[TabState]) -> Vec<crate::compared::SharedResult> {
    use filemar_fs::path::PlaceKind;
    let rules = filemar_platform::place_rules();
    let job = |t: &TabState| PlaceKind::of(std::path::Path::new(&t.path), &rules).compare_job();
    tabs.iter().filter_map(job).filter_map(crate::compared::get).collect()
}

impl Tabs {
    /// Tabs from a saved window or a bundle moved from another window.
    pub(crate) fn from_bundle(bundle: TabBundle) -> Tabs {
        let (tabs, active) = tabs_from_states(bundle.tabs, bundle.active);
        Tabs::new(tabs, bundle.groups.into_iter().map(Group::from).collect(), active)
    }

    /// All tabs as a bundle (session saving, a window merging into another one).
    pub(crate) fn bundle(&self) -> TabBundle {
        let tabs = tab_states(&self.tabs);
        TabBundle {
            results: compare_results(&tabs),
            tabs,
            groups: self.groups.iter().map(TabGroup::from).collect(),
            active: self.active,
        }
    }

    /// Removes the tabs `ids` and returns them as a bundle (moving them to another window). A group goes along
    /// with its name and color when all its tabs move – a dragged group, or a tab that is its group's only member;
    /// a tab leaving a group that keeps other tabs leaves the group. A group without tabs stays.
    pub(crate) fn take_bundle(&mut self, ids: &[u64]) -> TabBundle {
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
        let mut tabs: Vec<TabState> = tab_states(&taken);
        for tab in &mut tabs {
            if tab.group_id.as_ref().is_some_and(|gid| !groups.iter().any(|g| &g.id == gid)) {
                tab.group_id = None;
            }
        }
        TabBundle { results: compare_results(&tabs), tabs, groups, active: 0 }
    }

    /// Inserts the tabs of `bundle` at `at` and shows the bundle's active one (a loaded tab session shows the tab
    /// that was active when it was saved). Groups keep their id when this window has no group with that id, else
    /// the tabs join the existing group. Returns the new tabs' ids in the bundle's order.
    pub(crate) fn insert_bundle(&mut self, bundle: TabBundle, at: usize) -> Vec<u64> {
        let at = at.min(self.tabs.len());
        for group in bundle.groups {
            if self.group(&group.id).is_none() {
                let mut group = Group::from(group);
                // A group without tabs keeps its place among the inserted tabs.
                group.at = group.at.min(bundle.tabs.len()) + at;
                self.groups.push(group);
            }
        }
        let (tabs, active) = tabs_from_states(bundle.tabs, bundle.active);
        let shown = tabs.get(active).map(|t| t.id);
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
