//! Tabs dropped onto another tab, like in Firefox: onto a tab without a group both form a new one; near a tab's edges
//! they only move; a group's member just makes room (dropped next to it, the tab joins the group).

use super::drag::DragEnd;
use super::{Group, Tab, Tabs};
use std::path::PathBuf;

fn tab(path: &str, group: Option<&str>) -> Tab {
    let mut t = Tab::new(PathBuf::from(path));
    t.group = group.map(str::to_owned);
    t
}

/// Tabs /g (group g), /a, /b, /c. In a 2000-point bar with /c dragged: chip 0..30, /g 30..270, /a 270..510, /b
/// 510..750.
fn sample() -> Tabs {
    let group = Group::new("g".into(), "G".into(), filemar_core::folder_colors::Rgb(1, 2, 3));
    let tabs = vec![tab("/g", Some("g")), tab("/a", None), tab("/b", None), tab("/c", None)];
    Tabs::new(tabs, vec![group], 0)
}

/// Drags the last tab and releases it at window x `x`.
fn drop_last_at(tabs: &mut Tabs, x: f32) -> Option<DragEnd> {
    use super::bar::{Strip, layout};
    use super::drag::Drag;
    let strip = Strip { left: 0.0, right: 2000.0, top: 0.0, bottom: 40.0 };
    let ids = vec![tabs.tabs[tabs.tabs.len() - 1].id];
    let (pointer, grab) = (gpui::Point { x, y: 20.0 }, gpui::Point { x: 0.0, y: 0.0 });
    tabs.bar.drag = Some(Drag { ids, group: None, grab, pointer, detached: false, width: 240.0, shown_before: None });
    layout(tabs, strip, 0.0, 0.0, &mut |_, _| 30.0);
    tabs.release_drag()
}

fn order(tabs: &Tabs) -> Vec<(String, Option<String>)> {
    tabs.tabs.iter().map(|t| (t.path.to_string_lossy().into_owned(), t.group.clone())).collect()
}

fn entry(path: &str, group: Option<&str>) -> (String, Option<String>) {
    (path.to_owned(), group.map(str::to_owned))
}

#[test]
fn a_tab_dropped_over_a_member_joins_its_group_without_highlighting_it() {
    let mut tabs = sample();
    let end = drop_last_at(&mut tabs, 150.0);
    assert_eq!(tabs.bar.onto, None);
    assert!(matches!(end, Some(DragEnd::InBar)));
    let g = Some("g");
    assert_eq!(order(&tabs), [entry("/g", g), entry("/c", g), entry("/a", None), entry("/b", None)]);
}

#[test]
fn a_tab_dropped_onto_a_tab_without_a_group_forms_a_new_group_with_it() {
    let mut tabs = sample();
    let Some(DragEnd::NewGroup(id)) = drop_last_at(&mut tabs, 390.0) else { panic!("no new group") };
    let new = Some(id.as_str());
    assert_eq!(order(&tabs), [entry("/g", Some("g")), entry("/a", new), entry("/c", new), entry("/b", None)]);
}

#[test]
fn a_tab_dropped_at_the_edge_of_a_tab_moves_without_grouping() {
    let mut tabs = sample();
    drop_last_at(&mut tabs, 280.0);
    let none = None;
    assert_eq!(order(&tabs), [entry("/g", Some("g")), entry("/c", none), entry("/a", none), entry("/b", none)]);
}

#[test]
fn the_dragged_tab_is_shown_after_a_drop_onto_a_tab() {
    let mut tabs = sample();
    let dragged = tabs.tabs[3].id;
    drop_last_at(&mut tabs, 390.0);
    assert_eq!(tabs.active_tab().id, dragged);
}
