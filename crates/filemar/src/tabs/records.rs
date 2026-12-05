//! Conversion between live tabs and their saved records (`TabState`): a tab's state with its split ratio, the states
//! of a run of tabs with their split flags, and tabs with their split views from states and what only this process
//! has of them (`TabHere`).

use super::split::{SplitLink, SplitViews};
use super::tab::{PinState, Tab, TabId};
use crate::window_list::TabHere;
use filemar_core::session::TabState;
use filemar_fs::path::Place;

/// The saved state of a tab (its split ratio from `splits`; a tab outside a split view has the default). Fields this
/// port does not model yet (terminals) come from the restored state.
pub(super) fn tab_state(tab: &Tab, splits: &SplitViews) -> TabState {
    TabState {
        place: Some(tab.place().clone()),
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
    TabHere { compare_here: tab.compare_job().is_some(), parked: tab.parked().to_vec() }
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

/// Tabs made from saved states, with the split views they form and the index of the active one.
pub(super) struct RestoredTabs {
    pub(super) tabs: Vec<Tab>,
    pub(super) splits: SplitViews,
    pub(super) active: usize,
}

/// Tabs from saved states with what only this process has of them (`here`, by index; a missing entry counts as
/// empty), `active` the active one among `states`. A state that names no place (empty, a saved search stored by its
/// name before searches had ids) makes no tab, nor does a compare view whose result is gone: a split view loses its
/// pairing with such a half, and when the active tab is one of them, the next tab kept (else the one before) is
/// active.
pub(super) fn tabs_from_states(states: Vec<TabState>, here: &[TabHere], active: usize) -> RestoredTabs {
    let mut slots: Vec<Option<Tab>> = states.into_iter().map(tab_from_state).collect();
    let mut links = Vec::new();
    for pair in slots.windows(2) {
        if let [Some(left), Some(right)] = pair
            && left.saved().split
        {
            links.push(SplitLink { left: left.id(), right: right.id(), ratio: left.saved().split_ratio });
        }
    }
    // A compare view is kept only on a move within this process while its result lives (in memory with its job, or
    // held by the moving bundle); one read from disk or from another process is dropped.
    for (slot, here) in slots.iter_mut().zip(here) {
        let Some(tab) = slot else { continue };
        if let Some(id) = tab.compare_job().filter(|_| here.compare_here) {
            tab.content_mut().set_compared(crate::compared::get(id));
        }
        tab.set_parked(here.parked.clone());
    }
    for slot in &mut slots {
        if slot.as_ref().is_some_and(|t| t.compare_job().is_some() && t.content().compared().is_none()) {
            *slot = None;
        }
    }
    let active = active.min(slots.len().saturating_sub(1));
    let kept_before = slots.iter().take(active).filter(|t| t.is_some()).count();
    let mut tabs: Vec<Tab> = slots.into_iter().flatten().collect();
    for tab in &mut tabs {
        tab.saved_mut().split = false;
    }
    let kept = |id: TabId| tabs.iter().any(|t| t.id() == id);
    links.retain(|l| kept(l.left) && kept(l.right));
    let active = kept_before.min(tabs.len().saturating_sub(1));
    RestoredTabs { splits: SplitViews::new(links), tabs, active }
}

/// A tab from its saved state (none when it names no place); its folder is read when the tab is first shown.
pub(super) fn tab_from_state(state: TabState) -> Option<Tab> {
    let place = state.place.clone()?;
    let history = state.history.clone();
    let (group, pinned) = (state.group_id, state.pinned);
    let saved = TabState { history: Default::default(), ..state };
    Some(Tab::restored(place, history, group, PinState::of(pinned), saved))
}

/// The results of the compare views among `tabs`: the bundle holds them while the tabs move (the views that held
/// them go with the tabs they leave).
pub(super) fn compare_results(tabs: &[TabState]) -> Vec<crate::compared::SharedResult> {
    let job = |t: &TabState| match t.place {
        Some(Place::Compare(job)) => Some(job),
        _ => None,
    };
    tabs.iter().filter_map(job).filter_map(crate::compared::get).collect()
}
