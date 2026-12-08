//! Conversion between live tabs and their saved records (`TabState`): a tab's state, the states of a run of tabs
//! with their split views, and tabs with their split views from states and what only this process has of them
//! (`TabHere`). A record is made only here, when the tabs are saved, closed or moved.

use super::split::{SplitLink, SplitViews};
use super::tab::{PinState, SavedParts, Tab, TabId};
use crate::window_list::{MovingTab, TabHere};
use filemar_core::session::{SplitRatio, TabState};
use filemar_fs::path::Place;
use gpui::App;

/// The saved state of a tab on its own (not the left half of a split view); its terminal pane from the live shells
/// when `cx` is given ([`Tab::saved_parts`]).
pub(super) fn tab_state(tab: &Tab, cx: Option<&App>) -> TabState {
    let SavedParts { look, shows, pane } = tab.saved_parts(cx);
    TabState {
        place: Some(tab.place().clone()),
        content: shows,
        group_id: tab.group().cloned(),
        pinned: tab.pinned(),
        history: tab.history().clone(),
        terminals: pane,
        split: None,
        look,
    }
}

/// What only this process has of `tab`, which goes along when it moves to another window.
pub(super) fn tab_here(tab: &Tab) -> TabHere {
    TabHere { compare_here: tab.compare_job().is_some(), parked: tab.parked().to_vec() }
}

/// The saved states of `tabs` in order ([`tab_state`]); a split view is saved with its left half (only when its right
/// half is the next tab of `tabs`).
pub(super) fn tab_states(tabs: &[Tab], splits: &SplitViews, cx: Option<&App>) -> Vec<TabState> {
    let mut states: Vec<TabState> = tabs.iter().map(|t| tab_state(t, cx)).collect();
    for (i, pair) in tabs.windows(2).enumerate() {
        if splits.partner_id(pair[0].id()) == Some(pair[1].id()) {
            states[i].split = Some(splits.ratio_of(pair[0].id()).unwrap_or_default());
        }
    }
    states
}

/// Tabs made from saved states, with the split views they form and the index of the active one.
pub(super) struct RestoredTabs {
    pub(super) tabs: Vec<Tab>,
    pub(super) splits: SplitViews,
    pub(super) active: usize,
}

/// Tabs from saved states with what only this process has of them, `active` the active one among `moving`. A state that names no place (empty, a saved search stored by its
/// name before searches had ids) makes no tab, nor does a compare view whose result is gone: a split view loses its
/// pairing with such a half, and when the active tab is one of them, the next tab kept (else the one before) is
/// active.
pub(super) fn tabs_from_states(moving: Vec<MovingTab>, active: usize) -> RestoredTabs {
    let ratios: Vec<Option<SplitRatio>> = moving.iter().map(|t| t.state.split).collect();
    let mut slots: Vec<Option<Tab>> = (moving.into_iter())
        .map(|MovingTab { state, here }| {
            let mut tab = tab_from_state(state)?;
            if let Some(here) = here {
                take_here(&mut tab, here);
            }
            Some(tab)
        })
        .collect();
    let mut links = Vec::new();
    for (pair, ratio) in slots.windows(2).zip(&ratios) {
        if let [Some(left), Some(right)] = pair
            && let &Some(ratio) = ratio
        {
            links.push(SplitLink { left: left.id(), right: right.id(), ratio });
        }
    }
    for slot in &mut slots {
        if slot.as_ref().is_some_and(|t| t.compare_job().is_some() && t.content().compared().is_none()) {
            *slot = None;
        }
    }
    let active = active.min(slots.len().saturating_sub(1));
    let kept_before = slots.iter().take(active).filter(|t| t.is_some()).count();
    let tabs: Vec<Tab> = slots.into_iter().flatten().collect();
    let kept = |id: TabId| tabs.iter().any(|t| t.id() == id);
    links.retain(|l| kept(l.left) && kept(l.right));
    let active = kept_before.min(tabs.len().saturating_sub(1));
    RestoredTabs { splits: SplitViews::new(links), tabs, active }
}

/// `tab` takes what only this process had of it: its parked shells, and its compare view's result. A compare view
/// is kept only on a move within this process while its result lives (in memory with its job, or held by the moving
/// bundle); one read from disk or from another process is dropped.
fn take_here(tab: &mut Tab, here: TabHere) {
    if let Some(id) = tab.compare_job().filter(|_| here.compare_here) {
        tab.content_mut().set_compared(crate::compared::get(id));
    }
    tab.set_parked(here.parked);
}

/// A tab from its saved state (none when it names no place); its folder is read when the tab is first shown.
pub(super) fn tab_from_state(state: TabState) -> Option<Tab> {
    let TabState { place, content, group_id, pinned, history, terminals, split: _, look } = state;
    let saved = SavedParts { look, shows: content, pane: terminals };
    Some(Tab::restored(place?, history, group_id, PinState::of(pinned), saved))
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
