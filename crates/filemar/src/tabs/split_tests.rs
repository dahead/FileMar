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
