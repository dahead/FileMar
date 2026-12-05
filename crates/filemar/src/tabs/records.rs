//! Conversion between live tabs and their saved records (`TabState`): a tab's state with its split ratio, the states
//! of a run of tabs with their split flags, and tabs with their split views from states and what only this process
//! has of them (`TabHere`).

use super::split::SplitViews;
use super::tab::{PinState, Tab, TabId};
use crate::window_list::TabHere;
use filemar_core::session::TabState;
use std::path::PathBuf;

/// The saved state of a tab (its split ratio from `splits`; a tab outside a split view has the default). Fields this
/// port does not model yet (terminals) come from the restored state.
pub(super) fn tab_state(tab: &Tab, splits: &SplitViews) -> TabState {
    TabState {
        path: tab.path().to_string_lossy().into_owned(),
        group_id: tab.group().cloned(),
        pinned: tab.pinned(),
        history: tab.history().clone(),
        split: false,
        split_ratio: splits.ratio_of(tab.id()).unwrap_or_default(),
        ..tab.saved().clone()
    }
}

/// What only this process has of `tab`, which goes along when it moves to another window.
pub(super) fn tab_here(tab: &Tab) -> TabHere {
    TabHere { compare_here: tab.place().kind().compare_job().is_some(), parked: tab.parked().to_vec() }
}

/// The saved states of `tabs` in order; a split view is saved as its left half marked `split` (only when its
/// right half is the next tab of `tabs`).
pub(super) fn tab_states(tabs: &[Tab], splits: &SplitViews) -> Vec<TabState> {
    let mut states: Vec<TabState> = tabs.iter().map(|t| tab_state(t, splits)).collect();
    for (i, pair) in tabs.windows(2).enumerate() {
        states[i].split = splits.partner_id(pair[0].id()) == Some(pair[1].id());
    }
    states
}

/// Tabs from saved states with what only this process has of them (`here`, by index; a missing entry counts as
/// empty), the split views they form and the index of the active one (`active` among `states`). Tabs whose folder
/// text names no place (empty, a saved search stored by its name before searches had ids) are left out: a split view loses its pairing with such a half, and when the active tab is one of them, the
/// next tab kept (else the one before) is active.
pub(super) fn tabs_from_states(
    states: Vec<TabState>,
    here: &[TabHere],
    active: usize,
) -> (Vec<Tab>, SplitViews, usize) {
    let mut tabs: Vec<Tab> = states.into_iter().map(tab_from_state).collect();
    let mut links = Vec::new();
    for i in 1..tabs.len() {
        if tabs[i - 1].saved().split {
            links.push((tabs[i - 1].id(), tabs[i].id(), tabs[i - 1].saved().split_ratio));
        }
    }
    for tab in &mut tabs {
        tab.saved_mut().split = false;
    }
    // A compare view is kept only on a move within this process while its result lives (in memory with its job, or
    // held by the moving bundle); one read from disk or from another process is dropped.
    for (tab, here) in tabs.iter_mut().zip(here) {
        if let Some(id) = tab.place().kind().compare_job().filter(|_| here.compare_here) {
            tab.content_mut().set_compared(crate::compared::get(id));
        }
        tab.set_parked(here.parked.clone());
    }
    let gone_result = |t: &Tab| t.place().kind().compare_job().is_some() && t.content().compared().is_none();
    let empty = |t: &Tab| t.path().to_string_lossy().trim().is_empty() || t.place().place().is_none() || gone_result(t);
    let active = active.min(tabs.len().saturating_sub(1));
    let kept_before = tabs.iter().take(active).filter(|t| !empty(t)).count();
    let dropped: Vec<TabId> = tabs.iter().filter(|t| empty(t)).map(Tab::id).collect();
    tabs.retain(|t| !empty(t));
    links.retain(|&(a, b, _)| !dropped.contains(&a) && !dropped.contains(&b));
    let active = kept_before.min(tabs.len().saturating_sub(1));
    (tabs, SplitViews::new(links), active)
}

/// A tab from its saved state; its folder is read when the tab is first shown.
pub(super) fn tab_from_state(state: TabState) -> Tab {
    let (path, history) = (PathBuf::from(&state.path), state.history.clone());
    let (group, pinned) = (state.group_id, state.pinned);
    Tab::restored(path, history, group, PinState::of(pinned), TabState { history: Default::default(), ..state })
}

/// The results of the compare views among `tabs`: the bundle holds them while the tabs move (the views that held
/// them go with the tabs they leave).
pub(super) fn compare_results(tabs: &[TabState]) -> Vec<crate::compared::SharedResult> {
    use filemar_fs::path::PlaceKind;
    let rules = filemar_platform::place_rules();
    let job = |t: &TabState| PlaceKind::of(std::path::Path::new(&t.path), &rules).compare_job();
    tabs.iter().filter_map(job).filter_map(crate::compared::get).collect()
}
