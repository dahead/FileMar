//! Tab and group operations without a window: moving tabs between windows and keeping groups together.

use super::{Group, Tab, Tabs};
use std::path::PathBuf;

fn tab(group: Option<&str>) -> Tab {
    let mut t = Tab::new(PathBuf::from("/tmp"));
    t.group = group.map(str::to_owned);
    t
}

fn group(id: &str, color: (u8, u8, u8)) -> Group {
    Group::new(id.to_owned(), id.to_uppercase(), filemar_core::folder_colors::Rgb(color.0, color.1, color.2))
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
    assert_eq!(super::drag::target_group(&tabs, a3, 1, &units_without_a3(), 3), None);
}

#[test]
fn a_member_dropped_between_members_stays_in_its_group() {
    let tabs = three_in_a_group();
    let a3 = tabs.tabs[2].id;
    assert_eq!(super::drag::target_group(&tabs, a3, 1, &units_without_a3(), 2), Some("a"));
}

#[test]
fn a_tab_dropped_right_behind_a_chip_joins_the_group() {
    let tabs = three_in_a_group();
    let a3 = tabs.tabs[2].id;
    assert_eq!(super::drag::target_group(&tabs, a3, 1, &units_without_a3(), 1), Some("a"));
}

#[test]
fn a_tab_dropped_before_a_chip_stays_outside() {
    let tabs = three_in_a_group();
    let a3 = tabs.tabs[2].id;
    assert_eq!(super::drag::target_group(&tabs, a3, 1, &units_without_a3(), 0), None);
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
    super::menu::apply(tabs, super::menu::TabCmd::CloseOthers(tabs.tabs[3].id), &mut out);
    out
}

#[test]
fn closing_many_tabs_asks_when_the_setting_is_on() {
    let mut tabs = sample();
    tabs.confirm_close = true;
    let out = close_others_of(&mut tabs);
    assert!(matches!(out.as_slice(), [super::menu::BarAction::ConfirmClose(ids, None)] if ids.len() == 3));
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
    super::menu::close_now(&mut tabs, &ids, None, &mut out);
    assert!(matches!(out.as_slice(), [super::menu::BarAction::CloseWindow]));
}

/// Lays the bar out in a 1000 points wide strip at time `now`.
fn lay_out(tabs: &mut Tabs, now: f64) {
    let strip = super::bar::Strip { left: 0.0, right: 1000.0, top: 0.0, bottom: 40.0 };
    super::bar::layout(tabs, strip, now, 0.15, &mut |_, _| 30.0);
}

fn tab_x(tabs: &Tabs, index: usize) -> f32 {
    let id = tabs.tabs[index].id;
    tabs.bar.items.iter().find(|i| i.key == id).map_or(f32::NAN, |i| i.x)
}

#[test]
fn closing_a_tab_keeps_the_tabs_left_of_it_in_place() {
    let mut tabs = Tabs::new((0..4).map(|_| tab(None)).collect(), Vec::new(), 0);
    lay_out(&mut tabs, 0.0);
    let (x0, x1) = (tab_x(&tabs, 0), tab_x(&tabs, 1));
    tabs.close(2);
    lay_out(&mut tabs, 0.05);
    assert_eq!((tab_x(&tabs, 0), tab_x(&tabs, 1)), (x0, x1));
    // The tab right of the closed one slides into place instead of jumping.
    let moving = tab_x(&tabs, 2);
    lay_out(&mut tabs, 1.0);
    assert!(moving > tab_x(&tabs, 2));
}

#[test]
fn tabs_keep_their_width_after_a_close_until_the_pointer_leaves() {
    let mut tabs = Tabs::new((0..6).map(|_| tab(None)).collect(), Vec::new(), 0);
    lay_out(&mut tabs, 0.0);
    let width = tabs.bar.tab_width;
    assert!(width < crate::theme::metrics::TAB_MAX_WIDTH);
    tabs.bar.freeze_width();
    tabs.close(5);
    lay_out(&mut tabs, 1.0);
    assert_eq!(tabs.bar.tab_width, width);
    tabs.bar.frozen_width = None;
    lay_out(&mut tabs, 2.0);
    assert!(tabs.bar.tab_width > width);
}

#[test]
fn collapsed_group_members_shrink_into_the_chip() {
    let mut tabs = sample();
    lay_out(&mut tabs, 0.0);
    tabs.toggle_collapsed("b");
    lay_out(&mut tabs, 0.05);
    let b1 = tabs.tabs[2].id;
    let shrinking = tabs.bar.items.iter().find(|i| i.key == b1).map(|i| i.w);
    assert!(shrinking.is_some_and(|w| w > 0.0) && tabs.bar.animating);
    lay_out(&mut tabs, 1.0);
    assert_eq!(tabs.bar.items.iter().find(|i| i.key == b1).map(|i| i.w), Some(0.0));
}

/// Tabs: pinned, [a1 a2] (group a), plain; the first tab of group a is active.
fn with_pinned(position: filemar_core::settings::NewTabPosition) -> Tabs {
    let mut pinned = tab(None);
    pinned.pinned = true;
    let tabs = vec![pinned, tab(Some("a")), tab(Some("a")), tab(None)];
    let mut tabs = Tabs::new(tabs, vec![group("a", (1, 2, 3))], 1);
    tabs.new_tab_position = position;
    tabs
}

#[test]
fn new_tab_next_to_current_joins_the_current_group() {
    let mut tabs = with_pinned(filemar_core::settings::NewTabPosition::NextToCurrent);
    let at = tabs.open(PathBuf::from("/new"), None, Some("a".into()), false);
    assert_eq!((at, tabs.tabs[at].group.as_deref()), (2, Some("a")));
}

#[test]
fn new_tab_at_the_left_end_stays_behind_the_pinned_tabs_and_out_of_groups() {
    let mut tabs = with_pinned(filemar_core::settings::NewTabPosition::Left);
    let at = tabs.open(PathBuf::from("/new"), None, Some("a".into()), false);
    assert_eq!((at, tabs.tabs[at].group.as_deref(), tabs.group_span("a")), (1, None, 2..4));
}

#[test]
fn new_tab_at_the_right_end_is_last_and_out_of_groups() {
    let mut tabs = with_pinned(filemar_core::settings::NewTabPosition::Right);
    let at = tabs.open(PathBuf::from("/new"), None, Some("a".into()), true);
    assert_eq!((at, tabs.active, tabs.tabs[at].group.as_deref()), (4, 4, None));
}

#[test]
fn a_given_place_wins_over_the_setting() {
    let mut tabs = with_pinned(filemar_core::settings::NewTabPosition::Right);
    assert_eq!(tabs.open(PathBuf::from("/new"), Some(3), None, false), 3);
}

#[test]
fn new_tab_starts_in_the_default_view_but_a_duplicate_does_not() {
    let mut tabs = with_pinned(filemar_core::settings::NewTabPosition::Right);
    super::menu::apply(&mut tabs, super::menu::TabCmd::NewTab, &mut Vec::new());
    let id = tabs.tabs[1].id;
    super::menu::apply(&mut tabs, super::menu::TabCmd::Duplicate(id), &mut Vec::new());
    assert_eq!((tabs.tabs[5].default_view, tabs.tabs[2].default_view), (true, false));
}

/// A detached drag of `ids` released outside the window.
fn release_detached(tabs: &mut Tabs, ids: Vec<u64>) -> Option<super::drag::DragEnd> {
    let pending = super::drag::Pending {
        ids,
        group: None,
        origin: gpui::point(0.0, 0.0),
        grab: gpui::point(0.0, 0.0),
        width: 100.0,
        shown_before: None,
    };
    let mut drag = super::drag::Drag::start(pending, gpui::point(0.0, -500.0));
    drag.detached = true;
    tabs.bar.drag = Some(drag);
    tabs.release_drag()
}

#[test]
fn a_dragged_tab_that_closed_does_not_count_as_dragged_out() {
    use super::drag::DragEnd;
    let mut tabs = sample();
    let ids: Vec<u64> = tabs.tabs.iter().map(|t| t.id).collect();
    // a1, a2 and b1 are dragged; a1 closes during the drag: plain stays, so the window does not merge.
    tabs.close_many(&ids[..1]);
    match release_detached(&mut tabs, ids[..3].to_vec()) {
        Some(DragEnd::Detach { ids: moved, .. }) => assert_eq!(moved, ids[1..3]),
        _ => panic!("expected a detach of the tabs still open"),
    }
    let rest: Vec<u64> = tabs.tabs.iter().map(|t| t.id).collect();
    assert!(matches!(release_detached(&mut tabs, rest), Some(DragEnd::MergeWindow(_))));
    assert!(matches!(release_detached(&mut tabs, ids[..1].to_vec()), Some(DragEnd::InBar)));
}
