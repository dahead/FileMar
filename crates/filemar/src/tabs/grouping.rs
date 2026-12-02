//! The group use cases of a strip: create, add, remove, ungroup, keep, collapse, reorder, move, open in a group, and
//! the group a drop onto a tab makes. Members of a group always stand together; a tab added to a group moves as
//! little as that allows (not at all for a group without tabs), removing moves it right behind the group; a split
//! view joins and leaves as a whole. A group outlives its tabs; only "Ungroup" (for a group without tabs: "Delete
//! group") and "Close group" end it. Renaming and recoloring are `TabGroups`' own.

use super::places::GroupPlaces;
use super::split::SplitViews;
use super::strip::TabStrip;
use filemar_core::session::GroupId;
use std::path::PathBuf;

/// A strip borrowed for a group use case, with the split views it reads.
pub(crate) struct Grouping<'a> {
    strip: &'a mut TabStrip,
    pairs: &'a SplitViews,
}

impl<'a> Grouping<'a> {
    pub(crate) fn new(strip: &'a mut TabStrip, pairs: &'a SplitViews) -> Self {
        Self { strip, pairs }
    }

    fn places(&self) -> GroupPlaces<'_> {
        GroupPlaces::new(self.strip.tabs(), self.strip.groups(), self.pairs)
    }

    /// Moves group `id` before the previous group (`up`) or after the next one; tabs without a group stay.
    pub(crate) fn reorder_group(&mut self, id: &GroupId, up: bool) {
        let order = self.places().group_order();
        let Some(k) = order.iter().position(|g| g == id) else { return };
        let Some(other) = (if up { k.checked_sub(1).map(|p| &order[p]) } else { order.get(k + 1) }) else { return };
        if self.strip.group_span(id).is_empty() {
            self.put_empty_group(id, other, up);
        } else if self.strip.group_span(other).is_empty() {
            // Only the empty group's place moves: to the other side of this group.
            self.put_empty_group(other, id, !up);
        } else {
            let ids = self.strip.group_tab_ids(id);
            let span = self.strip.group_span(other);
            let to = if up { span.start } else { span.end - ids.len() };
            self.strip.move_tabs(&ids, to);
        }
        self.strip.normalize(self.pairs);
        self.strip.mark_changed();
    }

    /// Ends every group but `ids` (a window's tabs were replaced); their tabs leave them.
    pub(crate) fn keep_groups(&mut self, ids: &[GroupId]) {
        self.strip.groups_mut().retain(|g| ids.contains(&g.id));
        self.strip.normalize(self.pairs);
    }

    /// A new group without tabs at the end of the bar; returns its id.
    pub(crate) fn new_empty_group(&mut self) -> GroupId {
        let id = self.push_group();
        let end = self.strip.tabs().len();
        self.set_empty_slot(&id, end);
        self.strip.normalize(self.pairs);
        id
    }

    /// A new unnamed group in the next free color (no tabs yet, not placed yet).
    fn push_group(&mut self) -> GroupId {
        let tabs = self.strip.tabs().len();
        self.strip.groups_mut().push_new(tabs)
    }

    /// Puts tab `index` into a new group (with the other half of its split view); returns the group id.
    pub(crate) fn add_to_new_group(&mut self, index: usize) -> Option<GroupId> {
        if index >= self.strip.tabs().len() {
            return None;
        }
        let id = self.push_group();
        let ids = self.places().unit_ids(index);
        // Leaving its old group moves the tab behind that group: `index` may be another tab now.
        self.remove_from_group(index);
        self.join(&ids, &id, true);
        self.strip.normalize(self.pairs);
        Some(id)
    }

    /// Puts tab `index` into group `id`. The tab stays where it is when the group has no tabs (the group comes to
    /// it); next to a group with tabs it joins at the group's nearer end, since members stand together. A tab
    /// leaving another group first steps right behind that group, a pinned tab right behind the pinned tabs. A split
    /// view joins as a whole.
    pub(crate) fn add_to_group(&mut self, index: usize, id: &GroupId) {
        let Some(tab) = self.strip.tabs().get(index) else { return };
        if self.strip.groups().get(id).is_none() || tab.group() == Some(id) {
            return;
        }
        let tab_id = tab.id();
        self.strip.set_pinned(index, false, self.pairs);
        let Some(index) = self.strip.position_of(tab_id) else { return };
        let ids = self.places().unit_ids(index);
        self.remove_from_group(index);
        let Some(index) = ids.first().and_then(|&first| self.strip.position_of(first)) else { return };
        let span = self.strip.group_span(id);
        if !span.is_empty() {
            // `move_tabs` counts without the moved tabs: in front of the group is that many less from the left.
            self.strip.move_tabs(&ids, if index < span.start { span.start - ids.len() } else { span.end });
        }
        self.join(&ids, id, false);
        self.strip.normalize(self.pairs);
        self.strip.mark_changed();
    }

    /// Opens `paths` as new tabs in the background at the end of group `id`, or (`None`) in a new group right
    /// behind the active tab (behind its group, if it has one). Returns the group's id.
    pub(crate) fn open_in_group(&mut self, paths: &[PathBuf], id: Option<&GroupId>) -> Option<GroupId> {
        if paths.is_empty() {
            return None;
        }
        let id = match id {
            Some(id) => self.strip.groups().get(id)?.id.clone(),
            None => {
                let id = self.push_group();
                let active = self.strip.active();
                let tab_group = self.strip.active_tab().group();
                let behind = tab_group.map_or(active + 1, |g| self.strip.group_span(g).end);
                self.set_empty_slot(&id, behind);
                id
            }
        };
        for path in paths {
            let at = self.group_end(&id);
            self.strip.open(path.clone(), Some(at), Some(id.clone()), false, self.pairs);
        }
        Some(id)
    }

    /// Opens a new tab for `path` at the end of group `id` and shows it; returns its index.
    pub(crate) fn new_tab_in_group(&mut self, id: &GroupId, path: PathBuf) -> usize {
        let at = self.group_end(id);
        self.strip.open(path, Some(at), Some(id.clone()), true, self.pairs)
    }

    /// Where a new tab of group `id` opens: behind its last tab, or where a group without tabs stands.
    fn group_end(&self, id: &GroupId) -> usize {
        let span = self.strip.group_span(id);
        match self.strip.groups().get(id) {
            Some(group) if span.is_empty() => self.places().empty_slot(group),
            _ => span.end,
        }
    }

    /// Takes tab `index` (with the other half of its split view) out of its group and puts it right behind the group.
    pub(crate) fn remove_from_group(&mut self, index: usize) {
        let Some(gid) = self.strip.tabs().get(index).and_then(|t| t.group()).cloned() else { return };
        let ids = self.places().unit_ids(index);
        let span = self.strip.group_span(&gid);
        for &tab_id in &ids {
            if let Some(i) = self.strip.position_of(tab_id) {
                self.strip.tab_mut(i).set_group(None);
            }
        }
        self.strip.move_tabs(&ids, span.end - ids.len());
        self.strip.normalize(self.pairs);
    }

    /// Dissolves group `id`; its tabs stay.
    pub(crate) fn ungroup(&mut self, id: &GroupId) {
        for tab in self.strip.tabs_mut() {
            if tab.group() == Some(id) {
                tab.set_group(None);
            }
        }
        self.strip.groups_mut().retain(|g| &g.id != id);
        self.strip.normalize(self.pairs);
    }

    /// Collapses or expands group `id`: its tabs disappear into the chip. Collapsing the group of the active tab shows
    /// the nearest tab outside it, if there is one.
    pub(crate) fn toggle_collapsed(&mut self, id: &GroupId) {
        let span = self.strip.group_span(id);
        let Some(collapsed) = self.strip.groups().get(id).filter(|_| !span.is_empty()).map(|g| !g.collapsed) else {
            return;
        };
        self.strip.groups_mut().set_collapsed(id, collapsed);
        if collapsed && span.contains(&self.strip.active()) {
            let tabs = self.strip.tabs();
            let groups = self.strip.groups();
            let outside = (span.end..tabs.len())
                .chain((0..span.start).rev())
                .find(|&i| tabs[i].group().is_none_or(|g| !groups.get(g).is_some_and(|g| g.collapsed)));
            // With every tab in the group the active tab stays active, hidden in the chip with the others.
            if let Some(i) = outside {
                self.strip.activate(i);
            }
        }
    }

    /// Moves group `id` past the neighboring unit on the right (`right`) or left: a tab, a split view or a whole group.
    pub(crate) fn move_group(&mut self, id: &GroupId, right: bool) {
        let span = self.strip.group_span(id);
        if span.is_empty() {
            self.move_empty_group(id, right);
            return;
        }
        let ids = self.strip.group_tab_ids(id);
        let to = if right {
            if span.end >= self.strip.tabs().len() {
                return;
            }
            span.start + self.places().unit_span(span.end).len()
        } else {
            if span.start <= self.strip.pinned_count() {
                return;
            }
            span.start - self.places().unit_span(span.start - 1).len()
        };
        self.strip.move_tabs(&ids, to);
        self.strip.normalize(self.pairs);
    }

    /// Tabs `ids` dropped onto tab `target` (without a group) land right behind it and form a new group with it
    /// (returned).
    pub(crate) fn group_onto(&mut self, ids: &[u64], target: u64) -> Option<GroupId> {
        let mut rest = self.strip.tabs().iter().filter(|t| !ids.contains(&t.id()));
        let behind = rest.position(|t| t.id() == target)? + 1;
        self.strip.move_tabs(ids, behind);
        let group = self.push_group();
        let members: Vec<u64> = ids.iter().copied().chain([target]).collect();
        self.join(&members, &group, true);
        self.strip.normalize(self.pairs);
        Some(group)
    }

    /// Makes the tabs `ids` members of group `id` (`unpin`: pinned ones are unpinned in place first).
    fn join(&mut self, ids: &[u64], id: &GroupId, unpin: bool) {
        for &tab_id in ids {
            if let Some(i) = self.strip.position_of(tab_id) {
                let tab = self.strip.tab_mut(i);
                if unpin {
                    tab.set_pinned(false);
                }
                tab.set_group(Some(id.clone()));
            }
        }
        self.strip.mark_changed();
    }

    /// Puts group `id` without tabs before tab `at`.
    fn set_empty_slot(&mut self, id: &GroupId, at: usize) {
        let (at, after) = self.places().slot(at);
        self.strip.groups_mut().set_place(id, at, after);
    }

    /// Moves group `id` without tabs one place to the right (`right`) or left: past a tab, a split view or a whole
    /// group.
    fn move_empty_group(&mut self, id: &GroupId, right: bool) {
        let Some(at) = self.places().chip_slot(id) else { return };
        let to = if right {
            if at >= self.strip.tabs().len() {
                return;
            }
            self.places().unit_span(at).end
        } else {
            if at <= self.strip.pinned_count() {
                return;
            }
            self.places().unit_span(at - 1).start
        };
        self.set_empty_slot(id, to);
    }

    /// Puts group `id` without tabs right before (`before`) or right after group `other` in the bar.
    fn put_empty_group(&mut self, id: &GroupId, other: &GroupId, before: bool) {
        let Some(slot) = self.places().chip_slot(other) else { return };
        let other_empty = self.strip.group_span(other).is_empty();
        let at = if before || other_empty { slot } else { self.strip.group_span(other).end };
        self.set_empty_slot(id, at);
        // Two groups without tabs at one place stand in the order of the groups.
        if other_empty {
            let groups = self.strip.groups();
            let (Some(a), Some(b)) = (groups.index(id), groups.index(other)) else { return };
            if (a > b) == before {
                self.strip.groups_mut().swap(a, b);
            }
        }
    }
}
