//! Groups without tabs: they outlive their tabs and keep their place (the tab bar shows no chip for them), and only
//! end when deleted or closed.

use super::menu::{TabCmd, apply};
use super::{Group, Tab, Tabs};
use std::path::PathBuf;

fn tab(group: Option<&str>) -> Tab {
    let mut t = Tab::new(PathBuf::from("/tmp"));
    t.group = group.map(str::to_owned);
    t
}

fn group(id: &str) -> Group {
    Group::new(id.to_owned(), id.to_uppercase(), filemar_core::folder_colors::Rgb(1, 2, 3))
}

/// Tabs: [a1 a2] (group a), plain, and group b whose only tab was closed: its chip stands behind a2.
fn with_empty_b() -> Tabs {
    let tabs = vec![tab(Some("a")), tab(Some("a")), tab(Some("b")), tab(None)];
    let mut tabs = Tabs::new(tabs, vec![group("a"), group("b")], 0);
    tabs.close(2);
    tabs
}

#[test]
fn closing_the_last_tab_of_a_group_keeps_the_group_where_it_stood() {
    let tabs = with_empty_b();
    assert_eq!((tabs.chip_slot("b"), tabs.group_order()), (Some(2), vec!["a".to_owned(), "b".to_owned()]));
}

#[test]
fn an_empty_chip_stays_behind_its_tab_when_a_tab_left_of_it_closes() {
    let mut tabs = with_empty_b();
    tabs.close(0);
    assert_eq!(tabs.chip_slot("b"), Some(1));
}

#[test]
fn a_new_group_has_no_tabs_and_stands_at_the_end() {
    let mut tabs = with_empty_b();
    let id = tabs.new_empty_group();
    assert_eq!((tabs.tabs.len(), tabs.chip_slot(&id), tabs.group_order().last()), (3, Some(3), Some(&id)));
}

#[test]
fn a_new_tab_in_an_empty_group_opens_where_its_chip_stands() {
    let mut tabs = with_empty_b();
    tabs.new_tab_in_group("b", PathBuf::from("/new"));
    assert_eq!((tabs.group_span("b"), tabs.active), (2..3, 2));
}

#[test]
fn a_tab_added_to_an_empty_group_moves_to_its_chip() {
    let mut tabs = with_empty_b();
    tabs.add_to_group(0, "b");
    let order: Vec<_> = tabs.tabs.iter().map(|t| t.group.clone().unwrap_or_default()).collect();
    assert_eq!(order, ["a", "b", ""]);
}

#[test]
fn deleting_an_empty_group_removes_it() {
    let mut tabs = with_empty_b();
    apply(&mut tabs, TabCmd::Ungroup("b".into()), &mut Vec::new());
    assert!(tabs.group("b").is_none());
}

#[test]
fn closing_a_group_closes_its_tabs_and_ends_it() {
    let mut tabs = with_empty_b();
    apply(&mut tabs, TabCmd::CloseGroup("a".into()), &mut Vec::new());
    assert!(tabs.group("a").is_none() && tabs.tabs.len() == 1);
}

#[test]
fn an_empty_group_moves_up_past_the_previous_group() {
    let mut tabs = with_empty_b();
    tabs.reorder_group("b", true);
    assert_eq!((tabs.group_order(), tabs.chip_slot("b")), (vec!["b".to_owned(), "a".to_owned()], Some(0)));
}

#[test]
fn a_group_moves_down_past_an_empty_group_without_moving_tabs() {
    let mut tabs = with_empty_b();
    let ids: Vec<u64> = tabs.tabs.iter().map(|t| t.id).collect();
    tabs.reorder_group("a", false);
    let after: Vec<u64> = tabs.tabs.iter().map(|t| t.id).collect();
    assert_eq!((tabs.group_order(), after), (vec!["b".to_owned(), "a".to_owned()], ids));
}

#[test]
fn an_empty_group_keeps_its_place_in_the_saved_session() {
    let tabs = with_empty_b();
    let restored = Tabs::from_bundle(tabs.bundle());
    assert_eq!(restored.chip_slot("b"), Some(2));
}

#[test]
fn the_bar_shows_no_chip_for_a_group_without_tabs() {
    let mut tabs = with_empty_b();
    tabs.new_empty_group();
    let strip = super::bar::Strip { left: 0.0, right: 1000.0, top: 0.0, bottom: 40.0 };
    super::bar::layout(&mut tabs, strip, 0.0, 0.15, &mut |_, _| 30.0);
    let chips: Vec<u64> =
        (tabs.bar.items.iter()).filter(|i| matches!(i.kind, super::bar::Kind::Chip(_))).map(|i| i.key).collect();
    assert_eq!(chips, [super::bar::chip_key("a")]);
}

#[test]
fn a_group_moved_to_another_window_is_gone_here() {
    let tabs = vec![tab(Some("a")), tab(Some("a")), tab(None)];
    let mut tabs = Tabs::new(tabs, vec![group("a")], 0);
    let ids = tabs.group_tab_ids("a");
    tabs.take_bundle(&ids);
    assert!(tabs.group("a").is_none());
}

#[test]
fn groups_without_tabs_take_no_room_from_the_tabs() {
    let strip = super::bar::Strip { left: 0.0, right: 1000.0, top: 0.0, bottom: 40.0 };
    let mut tabs = with_empty_b();
    super::bar::layout(&mut tabs, strip, 0.0, 0.15, &mut |_, _| 30.0);
    let before = tabs.bar.tab_width;
    for _ in 0..8 {
        tabs.new_empty_group();
    }
    super::bar::layout(&mut tabs, strip, 0.0, 0.15, &mut |_, _| 30.0);
    assert_eq!(tabs.bar.tab_width, before);
}
