//! Tab group operations: create, add, remove, ungroup, close, collapse, rename, recolor. Members of a group always
//! stand together; adding a tab moves it to the end of its new group, removing moves it right behind the group.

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
        let mut infos: Vec<crate::windows::GroupInfo> = Vec::new();
        for tab in &self.tabs {
            let Some(id) = tab.group.as_deref() else { continue };
            match infos.last_mut() {
                Some(last) if last.id == id => last.tabs += 1,
                _ => {
                    if let Some(g) = self.group(id) {
                        infos.push(crate::windows::GroupInfo {
                            id: g.id.clone(),
                            name: g.name.clone(),
                            color: g.color,
                            tabs: 1,
                        });
                    }
                }
            }
        }
        infos
    }

    /// Groups in tab bar order (the order of their first tabs).
    pub fn group_order(&self) -> Vec<String> {
        let mut order: Vec<String> = Vec::new();
        for tab in &self.tabs {
            if let Some(g) = &tab.group
                && order.last() != Some(g)
                && !order.contains(g)
            {
                order.push(g.clone());
            }
        }
        order
    }

    /// Moves group `id` before the previous group (`up`) or after the next one; tabs without a group stay.
    pub fn reorder_group(&mut self, id: &str, up: bool) {
        let order = self.group_order();
        let Some(k) = order.iter().position(|g| g == id) else { return };
        let ids = self.group_tab_ids(id);
        let to = if up {
            let Some(prev) = k.checked_sub(1) else { return };
            self.group_span(&order[prev]).start
        } else {
            let Some(next) = order.get(k + 1) else { return };
            self.group_span(next).end - ids.len()
        };
        self.move_tabs(&ids, to);
        self.normalize();
        self.changed = true;
    }

    /// Puts tab `index` into a new group; returns the group id.
    pub fn add_to_new_group(&mut self, index: usize) -> Option<String> {
        if index >= self.tabs.len() {
            return None;
        }
        let used: Vec<Rgb> = self.groups.iter().map(|g| g.color).collect();
        let color = next_group_color(&used, self.tabs.len());
        let id = filemar_core::ids::new_id();
        self.groups.push(Group { id: id.clone(), name: String::new(), color, collapsed: false });
        self.remove_from_group(index);
        self.tabs[index].pinned = false;
        self.tabs[index].group = Some(id.clone());
        self.normalize();
        self.changed = true;
        Some(id)
    }

    /// Moves tab `index` to the end of group `id`.
    pub fn add_to_group(&mut self, index: usize, id: &str) {
        if index >= self.tabs.len() || self.group(id).is_none() {
            return;
        }
        let tab_id = self.tabs[index].id;
        self.tabs[index].group = None;
        self.tabs[index].pinned = false;
        let span = self.group_span(id);
        self.move_tabs(&[tab_id], if span.end > index { span.end - 1 } else { span.end });
        if let Some(i) = self.position_of(tab_id) {
            self.tabs[i].group = Some(id.to_owned());
        }
        self.normalize();
        self.changed = true;
    }

    /// Takes tab `index` out of its group and puts it right behind the group.
    pub fn remove_from_group(&mut self, index: usize) {
        let Some(gid) = self.tabs.get(index).and_then(|t| t.group.clone()) else { return };
        let tab_id = self.tabs[index].id;
        let span = self.group_span(&gid);
        self.tabs[index].group = None;
        self.move_tabs(&[tab_id], span.end - 1);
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
        self.normalize();
        self.changed = true;
    }

    /// Collapses or expands group `id`. Collapsing the group of the active tab shows the nearest tab outside it.
    pub fn toggle_collapsed(&mut self, id: &str) {
        let span = self.group_span(id);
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
                // Nothing else to show: the group stays open.
                None => {
                    if let Some(group) = self.group_mut(id) {
                        group.collapsed = false;
                    }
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

    /// Moves group `id` past the neighboring unit on the right (`right`) or left: a tab, or a whole group.
    pub fn move_group(&mut self, id: &str, right: bool) {
        let span = self.group_span(id);
        if span.is_empty() {
            return;
        }
        let ids = self.group_tab_ids(id);
        let to = if right {
            let Some(next) = self.tabs.get(span.end) else { return };
            let len = next.group.as_deref().map_or(1, |g| self.group_span(g).len());
            span.start + len
        } else {
            if span.start <= self.pinned_count() {
                return;
            }
            let prev = &self.tabs[span.start - 1];
            let len = prev.group.as_deref().map_or(1, |g| self.group_span(g).len());
            span.start - len
        };
        self.move_tabs(&ids, to);
        self.normalize();
    }

    /// Opens a new tab for `path` at the end of group `id` and shows it.
    pub fn new_tab_in_group(&mut self, id: &str, path: std::path::PathBuf) {
        let at = self.group_span(id).end;
        self.open(path, Some(at), Some(id.to_owned()), true);
    }
}
