//! Tab group operations: create, add, remove, ungroup, close, collapse, rename, recolor. Members of a group always
//! stand together; a tab added to a group moves as little as that allows (not at all for a group without tabs),
//! removing moves it right behind the group.
//! A group outlives its tabs; only "Ungroup" (for a group without tabs: "Delete group") and "Close group" end it.

use super::{Group, Tabs};
use filemar_core::folder_colors::{Rgb, next_group_color};

impl Tabs {
    /// Index range of the members of group `id` (empty if it has none).
    pub fn group_span(&self, id: &str) -> std::ops::Range<usize> {
        let start = self.tabs.iter().position(|t| t.group.as_deref() == Some(id));
        let Some(start) = start else { return 0..0 };
        let len = self.tabs[start..].iter().take_while(|t| t.group.as_deref() == Some(id)).count();
        start..start + len
    }

    /// Ids of the member tabs of group `id`.
    pub fn group_tab_ids(&self, id: &str) -> Vec<u64> {
        self.tabs[self.group_span(id)].iter().map(|t| t.id).collect()
    }

    /// The groups in tab bar order with their tab counts (for the other windows).
    pub fn group_infos(&self) -> Vec<crate::windows::GroupInfo> {
        (self.group_order().iter().filter_map(|id| self.group(id)))
            .map(|g| crate::windows::GroupInfo {
                id: g.id.clone(),
                name: g.name.clone(),
                color: g.color,
                tabs: self.group_span(&g.id).len(),
            })
            .collect()
    }

    /// Moves group `id` before the previous group (`up`) or after the next one; tabs without a group stay.
    pub fn reorder_group(&mut self, id: &str, up: bool) {
        let order = self.group_order();
        let Some(k) = order.iter().position(|g| g == id) else { return };
        let Some(other) = (if up { k.checked_sub(1).map(|p| &order[p]) } else { order.get(k + 1) }) else { return };
        if self.group_span(id).is_empty() {
            self.put_empty_group(id, other, up);
        } else if self.group_span(other).is_empty() {
            // Only the empty group's place moves: to the other side of this group.
            self.put_empty_group(other, id, !up);
        } else {
            let ids = self.group_tab_ids(id);
            let to = if up { self.group_span(other).start } else { self.group_span(other).end - ids.len() };
            self.move_tabs(&ids, to);
        }
        self.normalize();
        self.changed = true;
    }

    /// Ends every group but `ids` (a window's tabs were replaced); their tabs leave them.
    pub fn keep_groups(&mut self, ids: &[String]) {
        self.groups.retain(|g| ids.contains(&g.id));
        self.normalize();
        self.changed = true;
    }

    /// A new group without tabs at the end of the bar; returns its id.
    pub fn new_empty_group(&mut self) -> String {
        let id = self.push_group();
        let end = self.tabs.len();
        self.set_empty_slot(&id, end);
        self.normalize();
        self.changed = true;
        id
    }

    /// A new unnamed group in the next free color (no tabs yet, not placed yet).
    fn push_group(&mut self) -> String {
        let used: Vec<Rgb> = self.groups.iter().map(|g| g.color).collect();
        let color = next_group_color(&used, self.tabs.len());
        let id = filemar_core::ids::new_id();
        self.groups.push(Group::new(id.clone(), String::new(), color));
        id
    }

    /// Puts tab `index` into a new group (with the other half of its split view); returns the group id.
    pub fn add_to_new_group(&mut self, index: usize) -> Option<String> {
        if index >= self.tabs.len() {
            return None;
        }
        let id = self.push_group();
        let ids = self.unit_ids(index);
        // Leaving its old group moves the tab behind that group: `index` may be another tab now.
        self.remove_from_group(index);
        for tab_id in ids {
            if let Some(i) = self.position_of(tab_id) {
                self.tabs[i].pinned = false;
                self.tabs[i].group = Some(id.clone());
            }
        }
        self.normalize();
        self.changed = true;
        Some(id)
    }

    /// Puts tab `index` into group `id`. The tab stays where it is when the group has no tabs (the group comes to
    /// it); next to a group with tabs it joins at the group's nearer end, since members stand together. A tab
    /// leaving another group first steps right behind that group, a pinned tab right behind the pinned tabs. A split
    /// view joins as a whole.
    pub fn add_to_group(&mut self, index: usize, id: &str) {
        let Some(tab) = self.tabs.get(index) else { return };
        if self.group(id).is_none() || tab.group.as_deref() == Some(id) {
            return;
        }
        let tab_id = tab.id;
        self.set_pinned(index, false);
        let Some(index) = self.position_of(tab_id) else { return };
        let ids = self.unit_ids(index);
        self.remove_from_group(index);
        let Some(index) = ids.first().and_then(|&first| self.position_of(first)) else { return };
        let span = self.group_span(id);
        if !span.is_empty() {
            // `move_tabs` counts without the moved tabs: in front of the group is that many less from the left.
            self.move_tabs(&ids, if index < span.start { span.start - ids.len() } else { span.end });
        }
        for &tab_id in &ids {
            if let Some(i) = self.position_of(tab_id) {
                self.tabs[i].group = Some(id.to_owned());
            }
        }
        self.normalize();
        self.changed = true;
    }

    /// Opens `paths` as new tabs in the background at the end of group `id`, or (`None`) in a new group right
    /// behind the active tab (behind its group, if it has one). Returns the group's id.
    pub fn open_in_group(&mut self, paths: &[std::path::PathBuf], id: Option<&str>) -> Option<String> {
        if paths.is_empty() {
            return None;
        }
        let id = match id {
            Some(id) => self.group(id)?.id.clone(),
            None => {
                let id = self.push_group();
                let active = self.active_tab();
                let behind = active.group.as_deref().map_or(self.active + 1, |g| self.group_span(g).end);
                self.set_empty_slot(&id, behind);
                id
            }
        };
        for path in paths {
            let at = self.group_end(&id);
            self.open(path.clone(), Some(at), Some(id.clone()), false);
        }
        Some(id)
    }

    /// Where a new tab of group `id` opens: behind its last tab, or where a group without tabs stands.
    fn group_end(&self, id: &str) -> usize {
        let span = self.group_span(id);
        match self.group(id) {
            Some(group) if span.is_empty() => self.empty_slot(group),
            _ => span.end,
        }
    }

    /// Takes tab `index` (with the other half of its split view) out of its group and puts it right behind the group.
    pub fn remove_from_group(&mut self, index: usize) {
        let Some(gid) = self.tabs.get(index).and_then(|t| t.group.clone()) else { return };
        let ids = self.unit_ids(index);
        let span = self.group_span(&gid);
        for &tab_id in &ids {
            if let Some(i) = self.position_of(tab_id) {
                self.tabs[i].group = None;
            }
        }
        self.move_tabs(&ids, span.end - ids.len());
        self.normalize();
        self.changed = true;
    }

    /// Dissolves group `id`; its tabs stay.
    pub fn ungroup(&mut self, id: &str) {
        for tab in &mut self.tabs {
            if tab.group.as_deref() == Some(id) {
                tab.group = None;
            }
        }
        self.groups.retain(|g| g.id != id);
        self.normalize();
        self.changed = true;
    }

    /// Collapses or expands group `id`. Collapsing the group of the active tab shows the nearest tab outside it, or a new
    /// tab right of the group when every tab is in it.
    pub fn toggle_collapsed(&mut self, id: &str) {
        let span = self.group_span(id);
        if span.is_empty() {
            return;
        }
        let Some(group) = self.group_mut(id) else { return };
        group.collapsed = !group.collapsed;
        let collapsed = group.collapsed;
        if collapsed && span.contains(&self.active) {
            let outside = (span.end..self.tabs.len()).chain((0..span.start).rev()).find(|&i| {
                let g = self.tabs[i].group.as_deref();
                g.is_none_or(|g| !self.group(g).is_some_and(|g| g.collapsed))
            });
            match outside {
                Some(i) => self.active = i,
                // Every tab is in the group (like Firefox): a new tab in the active tab's folder opens right of it.
                None => {
                    let path = self.tabs[self.active].path.clone();
                    self.open(path, Some(span.end), None, true);
                }
            }
        }
        self.changed = true;
    }

    pub fn rename_group(&mut self, id: &str, name: &str) {
        if let Some(group) = self.group_mut(id) {
            group.name = name.trim().to_owned();
            self.changed = true;
        }
    }

    pub fn recolor_group(&mut self, id: &str, color: Rgb) {
        if let Some(group) = self.group_mut(id) {
            group.color = color;
            self.changed = true;
        }
    }

    /// Moves group `id` past the neighboring unit on the right (`right`) or left: a tab, a split view or a whole group.
    pub fn move_group(&mut self, id: &str, right: bool) {
        let span = self.group_span(id);
        if span.is_empty() {
            self.move_empty_group(id, right);
            return;
        }
        let ids = self.group_tab_ids(id);
        let to = if right {
            if span.end >= self.tabs.len() {
                return;
            }
            span.start + self.unit_span(span.end).len()
        } else {
            if span.start <= self.pinned_count() {
                return;
            }
            span.start - self.unit_span(span.start - 1).len()
        };
        self.move_tabs(&ids, to);
        self.normalize();
    }

    /// Opens a new tab for `path` at the end of group `id` and shows it; returns its index.
    pub fn new_tab_in_group(&mut self, id: &str, path: std::path::PathBuf) -> usize {
        let at = self.group_end(id);
        self.open(path, Some(at), Some(id.to_owned()), true)
    }
}
