//! The groups of a window's tabs in the order they were made (the bar's order comes from where they stand,
//! `GroupPlaces::group_order`). A group outlives its tabs: without tabs it stays (settings, session, "Add tab to
//! group") but has no chip in the tab bar. Which tabs a group has is the strip's order data.

use super::group::Group;
use super::tab::TabId;
use filemar_core::folder_colors::{Rgb, next_group_color};
use filemar_core::session::GroupId;

#[derive(Default)]
pub(crate) struct TabGroups {
    groups: Vec<Group>,
}

impl TabGroups {
    pub(crate) fn new(groups: Vec<Group>) -> Self {
        Self { groups }
    }

    /// Every group, in the order they were made (a chip's `Kind::Chip` index points here).
    pub(crate) fn all(&self) -> &[Group] {
        &self.groups
    }

    pub(crate) fn get(&self, id: &GroupId) -> Option<&Group> {
        self.groups.iter().find(|g| &g.id == id)
    }

    pub(crate) fn index(&self, id: &GroupId) -> Option<usize> {
        self.groups.iter().position(|g| &g.id == id)
    }

    /// A new unnamed group in the next free color (no tabs yet, not placed yet); returns its id.
    pub(super) fn push_new(&mut self, tabs: usize) -> GroupId {
        let used: Vec<Rgb> = self.groups.iter().map(|g| g.color).collect();
        let color = next_group_color(&used, tabs);
        let id = GroupId::new();
        self.groups.push(Group::new(id, String::new(), color));
        id
    }

    /// Adds `group` unless a group with its id exists; returns whether it was added.
    pub(super) fn add(&mut self, group: Group) -> bool {
        let new = self.get(&group.id).is_none();
        if new {
            self.groups.push(group);
        }
        new
    }

    /// Ends the groups `keep` says no to (their tabs leave them at the strip's next normalize).
    pub(super) fn retain(&mut self, keep: impl FnMut(&Group) -> bool) {
        self.groups.retain(keep);
    }

    /// Renames group `id` (trimmed); returns whether it exists.
    pub(crate) fn rename(&mut self, id: &GroupId, name: &str) -> bool {
        self.edit(id, |g| g.name = name.trim().to_owned())
    }

    /// Gives group `id` the color `color`; returns whether it exists.
    pub(crate) fn recolor(&mut self, id: &GroupId, color: Rgb) -> bool {
        self.edit(id, |g| g.color = color)
    }

    pub(super) fn set_collapsed(&mut self, id: &GroupId, collapsed: bool) -> bool {
        self.edit(id, |g| g.collapsed = collapsed)
    }

    /// Puts group `id` before tab `at`, behind tab `after` (`None`: first after the pinned tabs).
    pub(super) fn set_place(&mut self, id: &GroupId, at: usize, after: Option<TabId>) {
        self.edit(id, |g| (g.at, g.after) = (at, after));
    }

    /// Records the places of all groups (`places[k]` for group `k`: its slot, the tab before it, and whether it has
    /// no tabs, which also expands it).
    pub(super) fn record_places(&mut self, places: &[(usize, Option<TabId>, bool)]) {
        for (group, &(at, after, empty)) in self.groups.iter_mut().zip(places) {
            group.at = at;
            group.after = after;
            group.collapsed &= !empty;
        }
    }

    /// Swaps the groups at `a` and `b` (two groups without tabs at one place stand in this order).
    pub(super) fn swap(&mut self, a: usize, b: usize) {
        self.groups.swap(a, b);
    }

    fn edit(&mut self, id: &GroupId, change: impl FnOnce(&mut Group)) -> bool {
        let Some(group) = self.groups.iter_mut().find(|g| &g.id == id) else { return false };
        change(group);
        true
    }
}
