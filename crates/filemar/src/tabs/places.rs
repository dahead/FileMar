//! Where the groups stand. A group with tabs has its chip before its first tab; a group without tabs has no chip in
//! the tab bar but keeps its place where it stood when its last tab went (behind the tab it stood behind, or at its
//! old index when that tab is gone too) – never inside another group, never between the halves of a split view and
//! never among the pinned tabs. A tab added to it opens there, and the settings list the groups in this order. Also
//! the units tabs and groups move as: a split view moves as a whole.

use super::group::Group;
use super::groups::TabGroups;
use super::order;
use super::split::SplitViews;
use super::tab::Tab;
use filemar_core::session::GroupId;
use std::ops::Range;

/// A read-only view of an order of tabs (left to right), its groups and its split views.
pub(crate) struct GroupPlaces<'a> {
    tabs: &'a [Tab],
    groups: &'a TabGroups,
    pairs: &'a SplitViews,
}

impl<'a> GroupPlaces<'a> {
    pub(crate) fn new(tabs: &'a [Tab], groups: &'a TabGroups, pairs: &'a SplitViews) -> Self {
        Self { tabs, groups, pairs }
    }

    /// Index of the tab the group `group` without tabs stands before (`tabs.len()`: at the end).
    pub(crate) fn empty_slot(&self, group: &Group) -> usize {
        let tabs = self.tabs;
        let at = group.after.and_then(|id| order::position_of(tabs, id)).map_or(group.at, |i| i + 1);
        let at = at.clamp(order::pinned_count(tabs), tabs.len());
        // Not between two members of one group: behind that group.
        if let Some(left) = at.checked_sub(1).and_then(|i| tabs.get(i))
            && let Some(g) = left.group()
            && tabs.get(at).is_some_and(|right| right.group() == Some(g))
        {
            return order::group_span(tabs, g).end;
        }
        // Not between the halves of a split view either.
        if at > 0 && self.pairs.partner(tabs, at - 1) == Some(at) {
            return at + 1;
        }
        at
    }

    /// Index of the tab group `id` stands before: its first tab, or the slot of a group without tabs.
    pub(crate) fn chip_slot(&self, id: &GroupId) -> Option<usize> {
        let group = self.groups.get(id)?;
        let span = order::group_span(self.tabs, id);
        Some(if span.is_empty() { self.empty_slot(group) } else { span.start })
    }

    /// Groups in tab bar order: by where they stand; a group without tabs comes before a group that starts at the
    /// same tab, groups without tabs at the same place keep their order.
    pub(crate) fn group_order(&self) -> Vec<GroupId> {
        let groups = self.groups.all();
        let mut order: Vec<(usize, bool, usize)> = (groups.iter().enumerate())
            .map(|(k, g)| {
                let span = order::group_span(self.tabs, &g.id);
                if span.is_empty() { (self.empty_slot(g), false, k) } else { (span.start, true, k) }
            })
            .collect();
        order.sort_unstable();
        order.into_iter().map(|(_, _, k)| groups[k].id.clone()).collect()
    }

    /// The groups in tab bar order with their tab counts (for the other windows).
    pub(crate) fn group_infos(&self) -> Vec<crate::window_list::GroupInfo> {
        (self.group_order().iter().filter_map(|id| self.groups.get(id)))
            .map(|g| crate::window_list::GroupInfo {
                id: g.id.clone(),
                name: g.name.clone(),
                color: g.color,
                tabs: order::group_span(self.tabs, &g.id).len(),
            })
            .collect()
    }

    /// The tabs that go together with tab `index` into or out of a group: it and the other half of its split view,
    /// left half first.
    pub(crate) fn unit_ids(&self, index: usize) -> Vec<u64> {
        let tabs = self.tabs;
        match self.pairs.pair_of(tabs, index) {
            Some((left, right)) => vec![tabs[left].id(), tabs[right].id()],
            None => vec![tabs[index].id()],
        }
    }

    /// Index range of what a group moves past at tab `index`: the whole group the tab is in, else its split view, else
    /// the tab alone.
    pub(crate) fn unit_span(&self, index: usize) -> Range<usize> {
        if let Some(g) = self.tabs[index].group() {
            return order::group_span(self.tabs, g);
        }
        self.pairs.pair_of(self.tabs, index).map_or(index..index + 1, |(left, right)| left..right + 1)
    }

    /// Where every group stands now, for the strip to record (so a group that loses its last tab keeps its place):
    /// per group its slot, the tab before it, and whether it has no tabs.
    pub(super) fn record(&self) -> Vec<(usize, Option<u64>, bool)> {
        let pinned = order::pinned_count(self.tabs);
        (self.groups.all().iter())
            .map(|g| {
                let span = order::group_span(self.tabs, &g.id);
                let empty = span.is_empty();
                let at = if empty { self.empty_slot(g) } else { span.start };
                (at, (at > pinned).then(|| self.tabs[at - 1].id()), empty)
            })
            .collect()
    }

    /// The slot `at` clamped to the order and the tab right before it (`None`: first after the pinned tabs), for
    /// putting a group without tabs there.
    pub(super) fn slot(&self, at: usize) -> (usize, Option<u64>) {
        let pinned = order::pinned_count(self.tabs);
        let at = at.clamp(pinned, self.tabs.len());
        (at, (at > pinned).then(|| self.tabs[at - 1].id()))
    }
}
