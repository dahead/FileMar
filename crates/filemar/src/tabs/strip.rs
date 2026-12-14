//! The order of a window's tabs, the active tab and the groups (group membership is part of the order). Pinned tabs
//! stand first, members of a group stand together, the halves of a split view stand side by side in one group;
//! [`TabStrip::normalize`] restores that after every change. Which tabs form a split view comes in as a read-only
//! [`SplitViews`]; the group use cases are `Grouping`, where groups stand `GroupPlaces`.

use super::group::Group;
use super::groups::TabGroups;
use super::open_tab::{Activation, OpenTab};
use super::order;
use super::places::GroupPlaces;
use super::split::SplitViews;
use super::tab::{PinState, Tab, TabId};
use filemar_core::session::GroupId;
use filemar_core::settings::NewTabPosition;
use filemar_fs::path::Place;

pub(crate) struct TabStrip {
    tabs: Vec<Tab>,
    active: usize,
    groups: TabGroups,
    /// Where [`TabStrip::open`] puts a tab without a given place (the setting, kept in sync by the window).
    new_tab_position: NewTabPosition,
    /// The order, the active tab or the groups changed: the session should be saved.
    changed: bool,
}

impl TabStrip {
    pub(super) fn new(tabs: Vec<Tab>, groups: Vec<Group>, active: usize, pairs: &SplitViews) -> Self {
        let groups = TabGroups::new(groups);
        let mut s = Self { tabs, active, groups, new_tab_position: NewTabPosition::default(), changed: false };
        if s.tabs.is_empty() {
            s.tabs.push(Tab::new(Place::home_or_this_pc()));
        }
        s.active = s.active.min(s.tabs.len() - 1);
        s.normalize(pairs);
        // The active tab is never hidden in a collapsed group.
        s.activate(s.active);
        s.changed = false;
        s
    }

    pub(crate) fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    pub(crate) fn tab_mut(&mut self, index: usize) -> &mut Tab {
        &mut self.tabs[index]
    }

    pub(crate) fn tabs_mut(&mut self) -> std::slice::IterMut<'_, Tab> {
        self.tabs.iter_mut()
    }

    pub(crate) fn active(&self) -> usize {
        self.active
    }

    pub(crate) fn active_tab(&self) -> &Tab {
        &self.tabs[self.active]
    }

    pub(crate) fn active_tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    pub(crate) fn position_of(&self, id: TabId) -> Option<usize> {
        order::position_of(&self.tabs, id)
    }

    pub(crate) fn groups(&self) -> &TabGroups {
        &self.groups
    }

    /// The groups for a change of their own (name, color); counts as a change of the strip.
    pub(crate) fn groups_mut(&mut self) -> &mut TabGroups {
        self.changed = true;
        &mut self.groups
    }

    /// The group of tab `index`, if it has one.
    pub(crate) fn group_of(&self, index: usize) -> Option<&Group> {
        self.tabs.get(index).and_then(Tab::group).and_then(|g| self.groups.get(g))
    }

    /// The group a tab inserted at index `at` belongs to: the one of the tabs on both sides of that gap, so it lands
    /// inside a group only between two of its members.
    pub(crate) fn group_at_gap(&self, at: usize) -> Option<&GroupId> {
        let before = at.checked_sub(1).and_then(|i| self.tabs.get(i)).and_then(Tab::group)?;
        self.tabs.get(at).and_then(Tab::group).filter(|&g| g == before)
    }

    /// Number of pinned tabs (they stand first).
    pub(crate) fn pinned_count(&self) -> usize {
        order::pinned_count(&self.tabs)
    }

    /// Index range of the members of group `id` (empty if it has none).
    pub(crate) fn group_span(&self, id: &GroupId) -> std::ops::Range<usize> {
        order::group_span(&self.tabs, id)
    }

    /// Ids of the member tabs of group `id`.
    pub(crate) fn group_tab_ids(&self, id: &GroupId) -> Vec<TabId> {
        self.tabs[self.group_span(id)].iter().map(Tab::id).collect()
    }

    /// Shows tab `index` (expanding its group if it is collapsed).
    pub(crate) fn activate(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        if let Some(group) = self.group_of(index).filter(|g| g.collapsed).map(|g| g.id) {
            self.groups.set_collapsed(&group, false);
        }
        if self.active != index {
            self.active = index;
            self.changed = true;
        }
    }

    pub(crate) fn set_new_tab_position(&mut self, position: NewTabPosition) {
        self.new_tab_position = position;
    }

    /// Opens the tab `open` asks for; returns its index. Opened at the left or right end by the new-tab position, the
    /// tab stays out of its group: a group stays in one piece.
    pub(crate) fn open(&mut self, open: OpenTab, pairs: &SplitViews) -> usize {
        let OpenTab { place, at, mut group, activation, look } = open;
        let at = match (at, self.new_tab_position) {
            (Some(at), _) => at,
            (None, NewTabPosition::NextToCurrent) => self.active + 1,
            (None, NewTabPosition::Left) => {
                group = None;
                self.pinned_count()
            }
            (None, NewTabPosition::Right) => {
                group = None;
                self.tabs.len()
            }
        }
        .min(self.tabs.len());
        let mut tab = Tab::new(place);
        tab.set_group(group);
        tab.set_look(look);
        let id = tab.id();
        self.tabs.insert(at, tab);
        match activation {
            Activation::Front => self.activate(at),
            Activation::Behind if at <= self.active && self.tabs.len() > 1 => self.active += 1,
            Activation::Behind => {}
        }
        self.normalize(pairs);
        self.changed = true;
        self.position_of(id).unwrap_or(at)
    }

    /// Inserts `tabs` at `at` and shows tab `shown` among them (its group's places come with the groups).
    pub(super) fn insert(&mut self, at: usize, tabs: Vec<Tab>, shown: Option<TabId>, pairs: &SplitViews) {
        let at = at.min(self.tabs.len());
        self.tabs.splice(at..at, tabs);
        self.normalize(pairs);
        if let Some(i) = shown.and_then(|id| self.position_of(id)) {
            self.activate(i);
        }
        self.changed = true;
    }

    /// Takes tab `index` out (not the last tab) and shows the tab `show` (the other half of a split view whose
    /// focused half closed), else the next tab to the right, or the left one at the end, like the browsers.
    pub(super) fn close(&mut self, index: usize, show: Option<usize>, pairs: &SplitViews) -> Option<Tab> {
        if self.tabs.len() <= 1 || index >= self.tabs.len() {
            return None;
        }
        let tab = self.tabs.remove(index);
        if let Some(p) = show {
            self.active = if p > index { p - 1 } else { p };
        }
        if index < self.active || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        self.activate(self.active);
        self.normalize(pairs);
        self.changed = true;
        Some(tab)
    }

    /// Puts a closed tab back at `index` and shows it, in its group (`group`, recreated if it is gone).
    pub(super) fn reopen(&mut self, mut tab: Tab, index: usize, group: Option<Group>, pairs: &SplitViews) {
        if let Some(group) = group {
            self.groups.add(group);
        }
        let kept = tab.group().filter(|g| self.groups.get(g).is_some()).cloned();
        tab.set_group(kept);
        let at = index.min(self.tabs.len());
        self.tabs.insert(at, tab);
        self.activate(at);
        self.normalize(pairs);
        self.changed = true;
    }

    /// Moves the tabs `ids` (in this order) to index `to` of the remaining tabs (pinned tabs stay first).
    pub(crate) fn move_tabs(&mut self, ids: &[TabId], to: usize) {
        let active_id = self.tabs[self.active].id();
        let mut moved = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(i) = self.position_of(*id) {
                moved.push(self.tabs.remove(i));
            }
        }
        let to = to.min(self.tabs.len());
        self.tabs.splice(to..to, moved);
        if self.tabs.iter().skip_while(|t| t.pinned()).any(Tab::pinned) {
            self.tabs.sort_by_key(|t| !t.pinned());
        }
        self.active = self.position_of(active_id).unwrap_or(0);
        self.changed = true;
    }

    /// Removes the tabs `ids` (moving to another window); returns them in order.
    pub(super) fn take(&mut self, ids: &[TabId], pairs: &SplitViews) -> Vec<Tab> {
        let active_id = self.tabs[self.active].id();
        let mut taken = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(i) = self.position_of(*id) {
                taken.push(self.tabs.remove(i));
            }
        }
        match self.position_of(active_id) {
            Some(i) => self.active = i,
            None => self.active = self.active.min(self.tabs.len().saturating_sub(1)),
        }
        self.normalize(pairs);
        self.changed = true;
        taken
    }

    /// Pins or unpins tab `index` (a pinned tab leaves its group and moves to the pinned tabs at the left: their
    /// end when pinned, right behind them when unpinned).
    pub(super) fn set_pin(&mut self, index: usize, pin: PinState, pairs: &SplitViews) {
        let Some(tab) = self.tabs.get_mut(index) else { return };
        if tab.pin() == pin {
            return;
        }
        tab.set_pin(pin);
        if pin == PinState::Pinned {
            tab.set_group(None);
        }
        let active_id = self.tabs[self.active].id();
        let tab = self.tabs.remove(index);
        let at = self.pinned_count();
        self.tabs.insert(at, tab);
        self.active = self.position_of(active_id).unwrap_or(0);
        self.normalize(pairs);
        self.changed = true;
    }

    /// The order changed in a use case (`Grouping`): the session should be saved.
    pub(super) fn mark_changed(&mut self) {
        self.changed = true;
    }

    /// Whether the strip changed since the last call.
    pub(super) fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// Keeps pinned tabs first, group members together (later members move behind the first one) and split views
    /// side by side, and records where every group stands. Groups without tabs stay.
    pub(crate) fn normalize(&mut self, pairs: &SplitViews) {
        let active_id = self.tabs.get(self.active).map(Tab::id);
        for tab in &mut self.tabs {
            if tab.pinned() {
                tab.set_group(None);
            }
        }
        // Stable: pinned tabs keep their order, so do the others.
        if self.tabs.iter().skip_while(|t| t.pinned()).any(Tab::pinned) {
            self.tabs.sort_by_key(|t| !t.pinned());
        }
        let mut i = 0;
        while i < self.tabs.len() {
            let Some(gid) = self.tabs[i].group().cloned() else {
                i += 1;
                continue;
            };
            let mut end = i + 1;
            while end < self.tabs.len() && self.tabs[end].group() == Some(&gid) {
                end += 1;
            }
            // Pull later members of the same group to the end of this run.
            let mut j = end;
            while j < self.tabs.len() {
                if self.tabs[j].group() == Some(&gid) {
                    let tab = self.tabs.remove(j);
                    self.tabs.insert(end, tab);
                    end += 1;
                }
                j += 1;
            }
            i = end;
        }
        for tab in &mut self.tabs {
            if tab.group().is_some_and(|g| self.groups.get(g).is_none()) {
                tab.set_group(None);
            }
        }
        self.keep_pairs_together(pairs);
        if let Some(id) = active_id {
            self.active = self.position_of(id).unwrap_or(0);
        }
        let places = GroupPlaces::new(&self.tabs, &self.groups, pairs).record();
        self.groups.record_places(&places);
    }

    /// The halves of each split view stand side by side (the right half right behind the left one, the one that
    /// stands first) and share the left half's group. A pair with a pinned or missing half is not a pair here
    /// (`SplitViews::prune` ends it).
    fn keep_pairs_together(&mut self, pairs: &SplitViews) {
        let mut i = 0;
        while i < self.tabs.len() {
            let own = &self.tabs[i];
            let partner = pairs.partner_id(own.id()).filter(|_| !own.pinned());
            let Some(j) = partner.and_then(|id| self.position_of(id)).filter(|&j| !self.tabs[j].pinned()) else {
                i += 1;
                continue;
            };
            if j < i {
                // The right half of a pair whose left half came first: already in place.
                i += 1;
                continue;
            }
            if j > i + 1 {
                let tab = self.tabs.remove(j);
                self.tabs.insert(i + 1, tab);
            }
            let group = self.tabs[i].group().cloned();
            self.tabs[i + 1].set_group(group);
            i += 2;
        }
    }
}
