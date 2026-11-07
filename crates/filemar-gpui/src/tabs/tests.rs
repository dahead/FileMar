//! Tab and group operations without a window: moving tabs between windows and keeping groups together.

use super::{Group, Tab, Tabs};
use std::path::PathBuf;

fn tab(group: Option<&str>) -> Tab {
    let mut t = Tab::new(PathBuf::from("/tmp"));
    t.group = group.map(str::to_owned);
    t
}

fn group(id: &str, color: (u8, u8, u8)) -> Group {
    Group {
        id: id.to_owned(),
        name: id.to_uppercase(),
        color: filemar_core::folder_colors::Rgb(color.0, color.1, color.2),
        collapsed: false,
    }
}

/// Tabs: [a1 a2] (group a), [b1] (group b), plain.
fn sample() -> Tabs {
    let tabs = vec![tab(Some("a")), tab(Some("a")), tab(Some("b")), tab(None)];
    Tabs::new(tabs, vec![group("a", (1, 2, 3)), group("b", (4, 5, 6))], 0)
}

#[test]
fn moving_a_whole_group_keeps_its_name_and_color() {
    let mut tabs = sample();
    let ids = tabs.group_tab_ids("a");
    let bundle = tabs.take_bundle(&ids);
    assert_eq!(bundle.groups.iter().map(|g| (g.name.as_str(), g.color.0)).collect::<Vec<_>>(), [("A", 1)]);
}

#[test]
fn moved_group_tabs_stay_members() {
    let mut tabs = sample();
    let ids = tabs.group_tab_ids("a");
    let bundle = tabs.take_bundle(&ids);
    assert!(bundle.tabs.iter().all(|t| t.group_id.as_deref() == Some("a")));
}

#[test]
fn the_only_tab_of_a_group_takes_the_group_along() {
    let mut tabs = sample();
    let ids = tabs.group_tab_ids("b");
    let bundle = tabs.take_bundle(&ids);
    assert_eq!(bundle.tabs[0].group_id.as_deref(), Some("b"));
}

#[test]
fn one_tab_of_a_larger_group_leaves_it() {
    let mut tabs = sample();
    let id = tabs.tabs[0].id;
    let bundle = tabs.take_bundle(&[id]);
    assert!(bundle.groups.is_empty() && bundle.tabs[0].group_id.is_none());
}

#[test]
fn a_received_group_stays_together_inside_another_group() {
    let mut source = sample();
    let ids = source.group_tab_ids("a");
    let bundle = source.take_bundle(&ids);
    let mut target = Tabs::new(vec![tab(Some("c")), tab(Some("c"))], vec![group("c", (7, 8, 9))], 0);
    target.insert_bundle(bundle, 1);
    let order: Vec<_> = target.tabs.iter().map(|t| t.group.clone().unwrap_or_default()).collect();
    assert_eq!(order, ["c", "c", "a", "a"]);
}

#[test]
fn a_group_moved_in_the_bar_stays_together() {
    let mut tabs = sample();
    let ids = tabs.group_tab_ids("a");
    tabs.move_tabs(&ids, 2);
    tabs.normalize();
    let order: Vec<_> = tabs.tabs.iter().map(|t| t.group.clone().unwrap_or_default()).collect();
    assert_eq!(order, ["b", "", "a", "a"]);
}

/// The units of the bar for tabs [a1 a2 a3] (group a) and a plain tab while a3 is dragged: chip, a1, a2, plain.
fn units_without_a3() -> Vec<super::drag::Unit> {
    let unit = |first_tab, group, chip| super::drag::Unit { first_tab, group, chip, x0: 0.0, x1: 0.0 };
    vec![unit(0, Some(0), true), unit(0, Some(0), false), unit(1, Some(0), false), unit(2, None, false)]
}

fn three_in_a_group() -> Tabs {
    let tabs = vec![tab(Some("a")), tab(Some("a")), tab(Some("a")), tab(None)];
    Tabs::new(tabs, vec![group("a", (1, 2, 3))], 0)
}

#[test]
fn a_member_dropped_right_behind_its_group_leaves_it() {
    let tabs = three_in_a_group();
    let a3 = tabs.tabs[2].id;
    assert_eq!(super::drag::target_group(&tabs, a3, &units_without_a3(), 3), None);
}

#[test]
fn a_member_dropped_between_members_stays_in_its_group() {
    let tabs = three_in_a_group();
    let a3 = tabs.tabs[2].id;
    assert_eq!(super::drag::target_group(&tabs, a3, &units_without_a3(), 2), Some("a"));
}

#[test]
fn a_tab_dropped_right_behind_a_chip_joins_the_group() {
    let tabs = three_in_a_group();
    let a3 = tabs.tabs[2].id;
    assert_eq!(super::drag::target_group(&tabs, a3, &units_without_a3(), 1), Some("a"));
}

#[test]
fn a_tab_dropped_before_a_chip_stays_outside() {
    let tabs = three_in_a_group();
    let a3 = tabs.tabs[2].id;
    assert_eq!(super::drag::target_group(&tabs, a3, &units_without_a3(), 0), None);
}

#[test]
fn a_group_moves_down_past_the_next_group() {
    let mut tabs = sample();
    tabs.reorder_group("a", false);
    assert_eq!(tabs.group_order(), ["b", "a"]);
}

#[test]
fn group_infos_count_the_members_in_bar_order() {
    let tabs = sample();
    let infos: Vec<(String, usize)> = tabs.group_infos().into_iter().map(|g| (g.id, g.tabs)).collect();
    assert_eq!(infos, [("a".to_owned(), 2), ("b".to_owned(), 1)]);
}

fn close_others_of(tabs: &mut Tabs) -> Vec<super::menu::BarAction> {
    let mut out = Vec::new();
    super::menu::apply(tabs, super::menu::TabCmd::CloseOthers(3), &mut out);
    out
}

#[test]
fn closing_many_tabs_asks_when_the_setting_is_on() {
    let mut tabs = sample();
    tabs.confirm_close = true;
    let out = close_others_of(&mut tabs);
    assert!(matches!(out.as_slice(), [super::menu::BarAction::ConfirmClose(ids)] if ids.len() == 3));
}

#[test]
fn closing_many_tabs_closes_at_once_when_the_setting_is_off() {
    let mut tabs = sample();
    close_others_of(&mut tabs);
    assert_eq!(tabs.tabs.len(), 1);
}

#[test]
fn closing_every_tab_closes_the_window() {
    let mut tabs = sample();
    let ids: Vec<u64> = tabs.tabs.iter().map(|t| t.id).collect();
    let mut out = Vec::new();
    super::menu::close_now(&mut tabs, &ids, &mut out);
    assert!(matches!(out.as_slice(), [super::menu::BarAction::CloseWindow]));
}
