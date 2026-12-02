//! Conversion between a window's tabs and the [`TabBundle`] saved in the session or moved between windows: plain
//! functions over the parts (the tabs' own records are `records`).

use super::group::Group;
use super::records::{compare_results, tab_here, tab_states, tabs_from_states};
use super::window_tabs::Tabs;
use crate::window_list::TabBundle;
use filemar_core::session::TabGroup;

/// Tabs from a saved window or a bundle moved from another window.
pub(crate) fn tabs_from_bundle(bundle: TabBundle) -> Tabs {
    let (tabs, splits, active) = tabs_from_states(bundle.tabs, &bundle.here, bundle.active);
    Tabs::new(tabs, bundle.groups.into_iter().map(Group::from).collect(), active, splits)
}

/// All tabs as a bundle (session saving, a window merging into another one).
pub(crate) fn bundle(tabs: &Tabs) -> TabBundle {
    let strip = tabs.strip();
    let states = tab_states(strip.tabs(), tabs.splits());
    TabBundle {
        results: compare_results(&states),
        tabs: states,
        groups: strip.groups().all().iter().map(TabGroup::from).collect(),
        active: strip.active(),
        here: strip.tabs().iter().map(tab_here).collect(),
    }
}
