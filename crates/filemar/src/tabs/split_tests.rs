//! Split views without a window: making and ending them, keeping the halves together, closing one half and the
//! round trip through the session.

use super::{Group, Tab, Tabs};
use std::path::PathBuf;

fn tab(path: &str, group: Option<&str>) -> Tab {
    let mut t = Tab::new(PathBuf::from(path));
    t.group = group.map(str::to_owned);
    t
}

/// Tabs: /a, /b (group g), /c; /a is active.
fn sample() -> Tabs {
    let group = Group::new("g".into(), "G".into(), filemar_core::folder_colors::Rgb(1, 2, 3));
    Tabs::new(vec![tab("/a", None), tab("/b", Some("g")), tab("/c", None)], vec![group], 0)
}

fn paths(tabs: &Tabs) -> Vec<String> {
    tabs.tabs.iter().map(|t| t.path.to_string_lossy().into_owned()).collect()
}

#[test]
fn split_opens_the_other_half_right_of_the_tab_and_focuses_it() {
    let mut tabs = sample();
    let at = tabs.split(0, PathBuf::from("/a"));
    assert_eq!((at, tabs.active, tabs.pair_of(0)), (Some(1), 1, Some((0, 1))));
}

#[test]
fn a_split_tab_cannot_be_split_again() {
    let mut tabs = sample();
    tabs.split(0, PathBuf::from("/a"));
    assert_eq!(tabs.split(1, PathBuf::from("/x")), None);
}

#[test]
fn the_other_half_joins_the_group_of_the_tab() {
    let mut tabs = sample();
    tabs.split(1, PathBuf::from("/b"));
    assert_eq!(tabs.tabs[2].group.as_deref(), Some("g"));
}

#[test]
fn separating_keeps_both_tabs_side_by_side() {
    let mut tabs = sample();
    tabs.split(0, PathBuf::from("/x"));
    tabs.separate(1);
    assert_eq!((tabs.pair_of(0), paths(&tabs)), (None, vec!["/a".into(), "/x".into(), "/b".into(), "/c".into()]));
}

#[test]
fn normalize_pulls_the_other_half_back_beside_its_tab() {
    let mut tabs = sample();
    tabs.split(0, PathBuf::from("/x"));
    let moved = tabs.tabs[1].id;
    tabs.move_tabs(&[moved], 4);
    tabs.normalize();
    assert_eq!(tabs.pair_of(0), Some((0, 1)));
}

#[test]
fn closing_the_focused_half_shows_the_other_half_alone() {
    let mut tabs = sample();
    tabs.split(2, PathBuf::from("/x"));
    tabs.close(3);
    assert_eq!((paths(&tabs)[tabs.active].as_str(), tabs.pair_of(tabs.active)), ("/c", None));
}

#[test]
fn pinning_a_half_ends_its_split_view() {
    let mut tabs = sample();
    tabs.split(2, PathBuf::from("/x"));
    tabs.set_pinned(3, true);
    assert!(tabs.tabs.iter().all(|t| t.split.is_none()));
}

#[test]
fn split_views_survive_the_session_with_their_ratio() {
    let mut tabs = sample();
    tabs.split(2, PathBuf::from("/x"));
    tabs.set_split_ratio(2, 0.3);
    let restored = Tabs::from_bundle(tabs.bundle());
    assert_eq!((restored.pair_of(2), restored.split_ratio(3)), (Some((2, 3)), 0.3));
}

#[test]
fn a_half_moved_alone_to_another_window_is_a_plain_tab_there() {
    let mut tabs = sample();
    tabs.split(0, PathBuf::from("/x"));
    let id = tabs.tabs[1].id;
    let bundle = tabs.take_bundle(&[id]);
    let other = Tabs::from_bundle(bundle);
    assert!(other.tabs.iter().all(|t| t.split.is_none()) && tabs.tabs.iter().all(|t| t.split.is_none()));
}

/// Drags `ids` in a 2000-point bar and releases them at window x `x`.
fn drag_to(tabs: &mut Tabs, ids: Vec<u64>, x: f32) {
    use super::bar::{Strip, layout};
    use super::drag::Drag;
    let strip = Strip { left: 0.0, right: 2000.0, top: 0.0, bottom: 40.0 };
    let pointer = gpui::Point { x, y: 20.0 };
    let grab = gpui::Point { x: 0.0, y: 0.0 };
    tabs.bar.drag = Some(Drag { ids, group: None, grab, pointer, detached: false, width: 240.0, shown_before: None });
    layout(tabs, strip, 0.0, 0.0, &mut |_, _| 30.0);
    tabs.release_drag();
}

#[test]
fn dragging_the_handle_moves_the_whole_split_view() {
    let mut tabs = sample();
    tabs.split(0, PathBuf::from("/x"));
    let ids = vec![tabs.tabs[0].id, tabs.tabs[1].id];
    drag_to(&mut tabs, ids, 1900.0);
    assert_eq!(
        (paths(&tabs), tabs.pair_of(2)),
        (vec!["/b".into(), "/c".into(), "/a".into(), "/x".into()], Some((2, 3)))
    );
}

#[test]
fn dragging_a_half_away_ends_its_split_view() {
    let mut tabs = sample();
    tabs.split(0, PathBuf::from("/x"));
    let id = tabs.tabs[1].id;
    drag_to(&mut tabs, vec![id], 1900.0);
    assert!(tabs.tabs.iter().all(|t| t.split.is_none()));
}

#[test]
fn a_half_dropped_back_in_place_stays_in_its_split_view() {
    let mut tabs = sample();
    tabs.split(0, PathBuf::from("/x"));
    let id = tabs.tabs[1].id;
    drag_to(&mut tabs, vec![id], 250.0);
    assert_eq!(tabs.pair_of(0), Some((0, 1)));
}

#[test]
fn a_split_view_dragged_into_a_group_joins_it_with_both_halves() {
    let mut tabs = sample();
    tabs.split(0, PathBuf::from("/x"));
    let ids = vec![tabs.tabs[0].id, tabs.tabs[1].id];
    drag_to(&mut tabs, ids, 40.0);
    let groups: Vec<_> = tabs.tabs.iter().map(|t| t.group.as_deref()).collect();
    assert_eq!((groups, tabs.pair_of(0)), (vec![Some("g"), Some("g"), Some("g"), None], Some((0, 1))));
}

#[test]
fn pairing_moves_the_other_tab_beside_the_tab_into_its_group() {
    let mut tabs = sample();
    let a = tabs.pair_with(1, 2, false);
    assert_eq!((a, tabs.pair_of(1), tabs.tabs[2].group.as_deref()), (Some(1), Some((1, 2)), Some("g")));
}

#[test]
fn pairing_on_the_left_puts_the_other_tab_first() {
    let mut tabs = sample();
    tabs.pair_with(0, 2, true);
    assert_eq!(paths(&tabs)[..2], ["/c".to_owned(), "/a".to_owned()]);
}

#[test]
fn pairing_a_half_ends_its_old_split_view() {
    let mut tabs = sample();
    tabs.split(0, PathBuf::from("/x"));
    tabs.pair_with(3, 0, false);
    let paired: Vec<_> = tabs.tabs.iter().filter(|t| t.split.is_some()).map(|t| t.path.clone()).collect();
    assert_eq!(paired, [PathBuf::from("/c"), PathBuf::from("/a")]);
}

/// The group of every tab, in bar order.
fn groups(tabs: &Tabs) -> Vec<Option<&str>> {
    tabs.tabs.iter().map(|t| t.group.as_deref()).collect()
}

#[test]
fn the_right_half_goes_into_a_new_group_with_its_left_half() {
    let mut tabs = sample();
    tabs.split(2, PathBuf::from("/x"));
    let id = tabs.add_to_new_group(3).expect("a new group");
    let g = Some(id.as_str());
    assert_eq!((groups(&tabs)[2..].to_vec(), tabs.pair_of(3)), (vec![g, g], Some((2, 3))));
}

#[test]
fn the_right_half_joins_a_group_with_its_left_half() {
    let mut tabs = sample();
    tabs.split(2, PathBuf::from("/x"));
    tabs.add_to_group(3, "g");
    assert_eq!((groups(&tabs), tabs.pair_of(3)), (vec![None, Some("g"), Some("g"), Some("g")], Some((2, 3))));
}

#[test]
fn the_right_half_leaves_its_group_with_its_left_half() {
    let mut tabs = sample();
    tabs.split(1, PathBuf::from("/x"));
    tabs.remove_from_group(2);
    assert_eq!((groups(&tabs), tabs.pair_of(1)), (vec![None; 4], Some((1, 2))));
}

#[test]
fn a_group_moves_past_a_split_view_as_one_unit() {
    let mut tabs = sample();
    tabs.split(0, PathBuf::from("/x"));
    tabs.move_group("g", false);
    assert_eq!(
        (paths(&tabs), tabs.pair_of(1)),
        (vec!["/b".into(), "/a".into(), "/x".into(), "/c".into()], Some((1, 2)))
    );
    tabs.move_group("g", true);
    assert_eq!(paths(&tabs), vec!["/a".to_owned(), "/x".into(), "/b".into(), "/c".into()]);
}

#[test]
fn an_empty_group_moves_past_a_split_view_as_one_unit() {
    let mut tabs = sample();
    tabs.split(0, PathBuf::from("/x"));
    tabs.remove_from_group(2);
    tabs.move_empty_group("g", false);
    assert_eq!(tabs.chip_slot("g"), Some(0));
    tabs.move_empty_group("g", true);
    assert_eq!(tabs.chip_slot("g"), Some(2));
}

#[test]
fn a_tab_opened_right_of_a_left_half_lands_behind_the_split_view() {
    let mut tabs = sample();
    tabs.split(1, PathBuf::from("/x"));
    tabs.activate(1);
    let at = tabs.open(PathBuf::from("/s"), Some(tabs.active + 1), tabs.active_tab().group.clone(), false);
    assert_eq!((at, tabs.pair_of(1), tabs.tabs[at].group.as_deref()), (3, Some((1, 2)), Some("g")));
}

#[test]
fn a_split_view_is_as_wide_as_one_tab() {
    use super::bar::{Kind, Strip, layout};
    let mut tabs = sample();
    tabs.split(0, PathBuf::from("/x"));
    let strip = Strip { left: 0.0, right: 2000.0, top: 0.0, bottom: 40.0 };
    layout(&mut tabs, strip, 0.0, 0.0, &mut |_, _| 30.0);
    let width = |pick: &dyn Fn(Kind) -> bool| tabs.bar.items.iter().filter(|i| pick(i.kind)).map(|i| i.w).sum::<f32>();
    let pair = width(&|k| matches!(k, Kind::Pair(_) | Kind::Tab(0 | 1)));
    assert_eq!(pair, width(&|k| matches!(k, Kind::Tab(3))));
}
