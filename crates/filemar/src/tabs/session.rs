//! Conversion between live tabs and the session (`TabState`, `TabGroup`, the [`TabBundle`] moved between windows).

use super::{Group, Tab, Tabs, new_tab_id};
use crate::windows::TabBundle;
use filemar_core::session::{TabGroup, TabState};
use std::path::PathBuf;

/// The saved state of a tab. Fields this port does not model yet (terminals) come from the restored state.
pub fn tab_state(tab: &Tab) -> TabState {
    TabState {
        path: tab.path.to_string_lossy().into_owned(),
        group_id: tab.group.clone(),
        pinned: tab.pinned,
        history: tab.history.clone(),
        split: false,
        split_ratio: tab.split_ratio,
        compare_here: filemar_core::virtual_folder::compare_job(&tab.path).is_some(),
        ..tab.saved.clone()
    }
}

/// The saved states of `tabs` in order; a split view is saved as its left half marked `split` (only when its
/// right half is the next tab of `tabs`).
pub fn tab_states<'a>(tabs: impl IntoIterator<Item = &'a Tab>) -> Vec<TabState> {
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
pub fn tabs_from_states(states: Vec<TabState>, active: usize) -> (Vec<Tab>, usize) {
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
    use filemar_core::virtual_folder::compare_job;
    for tab in &mut tabs {
        if let Some(id) = compare_job(&tab.path).filter(|_| tab.saved.compare_here) {
            tab.compared = crate::compared::get(id);
        }
    }
    let gone_result = |t: &Tab| compare_job(&t.path).is_some() && t.compared.is_none();
    let empty = |t: &Tab| t.path.to_string_lossy().trim().is_empty() || gone_result(t);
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
pub fn tab_from_state(state: TabState) -> Tab {
    Tab {
        id: new_tab_id(),
        path: PathBuf::from(&state.path),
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
    let job = |t: &TabState| filemar_core::virtual_folder::compare_job(std::path::Path::new(&t.path));
    tabs.iter().filter_map(job).filter_map(crate::compared::get).collect()
}

impl Tabs {
    /// Tabs from a saved window or a bundle moved from another window.
    pub fn from_bundle(bundle: TabBundle) -> Tabs {
        let (tabs, active) = tabs_from_states(bundle.tabs, bundle.active);
        Tabs::new(tabs, bundle.groups.into_iter().map(Group::from).collect(), active)
    }

    /// All tabs as a bundle (session saving, a window merging into another one).
    pub fn bundle(&self) -> TabBundle {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn state(path: &str) -> TabState {
        TabState { path: path.to_owned(), ..Default::default() }
    }

    fn paths(tabs: &[Tab]) -> Vec<String> {
        tabs.iter().map(|t| t.path.to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn the_active_tab_stays_active_when_empty_tabs_before_it_are_left_out() {
        let (tabs, active) = tabs_from_states(vec![state(""), state("/a"), state(" "), state("/b")], 3);
        assert_eq!(paths(&tabs), ["/a", "/b"]);
        assert_eq!(tabs[active].path, PathBuf::from("/b"));
    }

    #[test]
    fn an_empty_active_tab_hands_over_to_the_next_one_kept() {
        let (tabs, active) = tabs_from_states(vec![state("/a"), state(""), state("/b")], 1);
        assert_eq!(tabs[active].path, PathBuf::from("/b"));
        let (tabs, active) = tabs_from_states(vec![state("/a"), state("")], 1);
        assert_eq!(tabs[active].path, PathBuf::from("/a"));
    }

    #[test]
    fn a_compare_view_is_kept_only_from_this_process_while_its_result_lives() {
        let result: crate::compared::SharedResult = Default::default();
        crate::compared::register(u64::MAX - 1, &result);
        let view = filemar_core::virtual_folder::compare_path(u64::MAX - 1).to_string_lossy().into_owned();
        let here = TabState { compare_here: true, ..state(&view) };
        let (tabs, _) = tabs_from_states(vec![state("/a"), state(&view), here.clone()], 0);
        assert_eq!(paths(&tabs), ["/a", view.as_str()]);
        assert!(tabs[1].compared.is_some());
        drop((tabs, result));
        let (tabs, _) = tabs_from_states(vec![state("/a"), here], 0);
        assert_eq!(paths(&tabs), ["/a"]);
    }

    #[test]
    fn a_split_view_with_an_empty_half_is_no_split_view() {
        let left = TabState { split: true, ..state("/a") };
        let (tabs, _) = tabs_from_states(vec![left, state("")], 0);
        assert_eq!(tabs.len(), 1);
        assert!(tabs[0].split.is_none());
    }
}
