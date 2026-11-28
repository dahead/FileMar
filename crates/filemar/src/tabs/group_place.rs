//! Where the groups stand. A group with tabs has its chip before its first tab; a group without tabs has no chip in
//! the tab bar but keeps its place where it stood when its last tab went (behind the tab it stood behind, or at its
//! old index when that tab is gone too) – never inside another group and never among the pinned tabs. A tab added to
//! it opens there, and the settings list the groups in this order.

use super::{Group, Tabs};

impl Tabs {
    /// Index of the tab the empty group `group` stands before (`tabs.len()`: at the end).
    pub(crate) fn empty_slot(&self, group: &Group) -> usize {
        let at = group.after.and_then(|id| self.position_of(id)).map_or(group.at, |i| i + 1);
        let at = at.clamp(self.pinned_count(), self.tabs.len());
        // Not between two members of one group: behind that group.
        if let Some(left) = at.checked_sub(1).and_then(|i| self.tabs.get(i))
            && let Some(g) = left.group.as_deref()
            && self.tabs.get(at).is_some_and(|right| right.group.as_deref() == Some(g))
        {
            return self.group_span(g).end;
        }
        // Not between the halves of a split view either.
        if at > 0 && self.partner(at - 1) == Some(at) {
            return at + 1;
        }
        at
    }

    /// Index of the tab group `id` stands before: its first tab, or the slot of an empty group.
    pub(crate) fn chip_slot(&self, id: &str) -> Option<usize> {
        let group = self.group(id)?;
        let span = self.group_span(id);
        Some(if span.is_empty() { self.empty_slot(group) } else { span.start })
    }

    /// Records where every group stands (called by [`Tabs::normalize`]), so a group that loses its last tab keeps its
    /// place. An empty group is never collapsed.
    pub(super) fn place_groups(&mut self) {
        let pinned = self.pinned_count();
        for k in 0..self.groups.len() {
            let span = self.group_span(&self.groups[k].id);
            let empty = span.is_empty();
            let at = if empty { self.empty_slot(&self.groups[k]) } else { span.start };
            let after = (at > pinned).then(|| self.tabs[at - 1].id);
            let group = &mut self.groups[k];
            group.at = at;
            group.after = after;
            group.collapsed &= !empty;
        }
    }

    /// Puts the empty group `id` before tab `at`.
    pub(super) fn set_empty_slot(&mut self, id: &str, at: usize) {
        let pinned = self.pinned_count();
        let at = at.clamp(pinned, self.tabs.len());
        let after = (at > pinned).then(|| self.tabs[at - 1].id);
        if let Some(group) = self.group_mut(id) {
            group.at = at;
            group.after = after;
        }
        self.changed = true;
    }

    /// Groups in tab bar order: by where they stand; an empty group comes before a group that starts at the same tab,
    /// empty groups at the same place keep their order.
    pub(crate) fn group_order(&self) -> Vec<String> {
        let mut order: Vec<(usize, bool, usize)> = self
            .groups
            .iter()
            .enumerate()
            .map(|(k, g)| {
                let span = self.group_span(&g.id);
                if span.is_empty() { (self.empty_slot(g), false, k) } else { (span.start, true, k) }
            })
            .collect();
        order.sort_unstable();
        order.into_iter().map(|(_, _, k)| self.groups[k].id.clone()).collect()
    }

    /// Moves the empty group `id` one place to the right (`right`) or left: past a tab, a split view or a whole group.
    pub(super) fn move_empty_group(&mut self, id: &str, right: bool) {
        let Some(at) = self.chip_slot(id) else { return };
        let to = if right {
            if at >= self.tabs.len() {
                return;
            }
            self.unit_span(at).end
        } else {
            if at <= self.pinned_count() {
                return;
            }
            self.unit_span(at - 1).start
        };
        self.set_empty_slot(id, to);
    }

    /// Puts the empty group `id` right before (`before`) or right after group `other` in the bar.
    pub(super) fn put_empty_group(&mut self, id: &str, other: &str, before: bool) {
        let Some(slot) = self.chip_slot(other) else { return };
        let other_empty = self.group_span(other).is_empty();
        let at = if before || other_empty { slot } else { self.group_span(other).end };
        self.set_empty_slot(id, at);
        // Two empty chips at one place stand in the order of `groups`.
        if other_empty {
            let (Some(a), Some(b)) = (self.group_index(id), self.group_index(other)) else { return };
            if (a > b) == before {
                self.groups.swap(a, b);
            }
        }
    }

    fn group_index(&self, id: &str) -> Option<usize> {
        self.groups.iter().position(|g| g.id == id)
    }
}
