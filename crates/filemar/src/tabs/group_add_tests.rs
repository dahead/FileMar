//! Adding tabs to groups: a tab moves as little as possible (not at all for a group without tabs), and folders open
//! as new tabs in a new or an existing group.

use super::{Group, Tab, Tabs};
use std::path::PathBuf;

fn tab(name: &str, group: Option<&str>) -> Tab {
    let mut t = Tab::new(PathBuf::from(format!("/{name}")));
    t.group = group.map(str::to_owned);
    t
}

fn group(id: &str) -> Group {
    Group::new(id.to_owned(), id.to_uppercase(), filemar_core::folder_colors::Rgb(1, 2, 3))
}

/// The tabs' folder names in bar order, as "a1 a2 x".
fn names(tabs: &Tabs) -> String {
    let names: Vec<_> = tabs.tabs.iter().map(|t| t.path.to_string_lossy().trim_start_matches('/').to_owned()).collect();
    names.join(" ")
}

/// Tabs a1 a2 (group a), x, p; active a1.
fn bar() -> Tabs {
    let tabs = vec![tab("a1", Some("a")), tab("a2", Some("a")), tab("x", None), tab("p", None)];
    Tabs::new(tabs, vec![group("a")], 0)
}

#[test]
fn a_tab_added_to_a_group_without_tabs_stays_where_it_is() {
    let mut tabs = bar();
    let id = tabs.new_empty_group();
    tabs.add_to_group(2, &id);
    assert_eq!((names(&tabs), tabs.group_span(&id)), ("a1 a2 x p".to_owned(), 2..3));
}

#[test]
fn a_tab_right_of_a_group_joins_it_at_its_end() {
    let mut tabs = bar();
    tabs.add_to_group(3, "a");
    assert_eq!(names(&tabs), "a1 a2 p x");
}

#[test]
fn a_tab_left_of_a_group_joins_it_at_its_start() {
    let tabs = vec![tab("p", None), tab("x", None), tab("a1", Some("a")), tab("a2", Some("a"))];
    let mut tabs = Tabs::new(tabs, vec![group("a")], 0);
    tabs.add_to_group(0, "a");
    assert_eq!((names(&tabs), tabs.group_span("a")), ("x p a1 a2".to_owned(), 1..4));
}

#[test]
fn a_tab_next_to_its_new_group_does_not_move() {
    let mut tabs = bar();
    tabs.add_to_group(2, "a");
    assert_eq!((names(&tabs), tabs.group_span("a")), ("a1 a2 x p".to_owned(), 0..3));
}

#[test]
fn folders_open_in_a_new_group_behind_the_active_tabs_group_in_the_background() {
    let mut tabs = bar();
    let paths = [PathBuf::from("/n1"), PathBuf::from("/n2")];
    let id = tabs.open_in_group(&paths, None).expect("a new group");
    assert_eq!((names(&tabs), tabs.group_span(&id), tabs.active), ("a1 a2 n1 n2 x p".to_owned(), 2..4, 0));
}

#[test]
fn folders_open_at_the_end_of_an_existing_group() {
    let mut tabs = bar();
    tabs.open_in_group(&[PathBuf::from("/n1")], Some("a"));
    assert_eq!((names(&tabs), tabs.group_span("a")), ("a1 a2 n1 x p".to_owned(), 0..3));
}

/// Leaving its old group moves the tab behind it: the new group must still get that tab, not its old neighbor.
#[test]
fn a_grouped_tab_moves_into_a_new_group_of_its_own() {
    let mut tabs = bar();
    let id = tabs.add_to_new_group(0).expect("a new group");
    let grouped: Vec<_> = tabs.tabs.iter().filter(|t| t.group.as_deref() == Some(id.as_str())).collect();
    assert_eq!(grouped.len(), 1);
    assert_eq!(grouped[0].path, PathBuf::from("/a1"));
    assert_eq!(tabs.group_span("a").len(), 1);
}

/// The only tabs are in the group: collapsing it opens a new tab right of it in the active tab's folder.
#[test]
fn collapsing_a_group_of_every_tab_opens_a_new_tab_right_of_it() {
    let mut tabs = Tabs::new(vec![tab("a1", Some("a")), tab("a2", Some("a"))], vec![group("a")], 1);
    tabs.toggle_collapsed("a");
    let collapsed = tabs.group("a").is_some_and(|g| g.collapsed);
    assert_eq!(
        (names(&tabs), tabs.active, tabs.tabs[2].group.is_none(), collapsed),
        ("a1 a2 a2".to_owned(), 2, true, true)
    );
}
