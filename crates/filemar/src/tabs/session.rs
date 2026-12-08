//! Conversion between a window's tabs and the [`TabBundle`] saved in the session or moved between windows: plain
//! functions over the parts (the tabs' own records are `records`).

use super::group::Group;
use super::records::{compare_results, tab_here, tab_states, tabs_from_states};
use super::window_tabs::Tabs;
use crate::window_list::{MovingTab, TabBundle};
use filemar_core::session::TabGroup;

/// Tabs from a saved window or a bundle moved from another window.
pub(crate) fn tabs_from_bundle(bundle: TabBundle) -> Tabs {
    // The compare views' results stay held until the tabs have taken them.
    let TabBundle { tabs, groups, active, results: _held } = bundle;
    let restored = tabs_from_states(tabs, active);
    let groups = groups.into_iter().map(Group::from).collect();
    Tabs::new(restored.tabs, groups, restored.active, restored.splits)
}

/// All tabs as a bundle (session saving, a window merging into another one); their terminal panes from the live
/// shells when `cx` is given, else as parked.
pub(crate) fn bundle(tabs: &Tabs, cx: Option<&gpui::App>) -> TabBundle {
    let strip = tabs.strip();
    let states = tab_states(strip.tabs(), tabs.splits(), cx);
    let groups = strip.groups().all().iter().map(TabGroup::from).collect();
    let results = compare_results(&states);
    let tabs = (states.into_iter().zip(strip.tabs()))
        .map(|(state, tab)| MovingTab { state, here: Some(tab_here(tab)) })
        .collect();
    TabBundle { tabs, groups, active: strip.active(), results }
}
