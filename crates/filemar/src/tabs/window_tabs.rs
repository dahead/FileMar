//! The coordinator of one window's tabs. It holds the parts – the order ([`TabStrip`]), the split views
//! ([`SplitViews`]), the closed tabs ([`ClosedTabs`]) and the tab bar ([`TabBar`]) – and has exactly the operations
//! that change more than one of them: open, close, reopen, pin, split, pair, separate, the split ratio, a drop in the
//! bar, and taking and inserting a bundle of tabs. Everything else is the parts' own, reached through the accessors;
//! the group use cases through [`Tabs::grouping`], where groups stand through [`Tabs::places`].

use super::OpenTab;
use super::bar::TabBar;
use super::closed::{ClosedTab, ClosedTabs};
use super::drag::{DragEnd, DragFinish, DraggedHalf, DropRequest};
use super::group::Group;
use super::grouping::Grouping;
use super::places::GroupPlaces;
use super::records;
use super::split::{Half, SplitViews};
use super::strip::TabStrip;
use super::tab::{PinState, Tab, TabId};
use crate::window_list::{MovingTab, TabBundle};
use filemar_core::session::GroupId;
use filemar_core::session::{SplitRatio, TabGroup};
use filemar_fs::path::Place;

pub(crate) struct Tabs {
    strip: TabStrip,
    splits: SplitViews,
    closed: ClosedTabs,
    bar: TabBar,
    /// A tab's own state changed (navigation, shells): the session should be saved. The parts keep their own flags.
    changed: bool,
    /// Ask before closing many tabs at once (the setting, kept in sync by the window).
    confirm_close: bool,
}

impl Tabs {
    /// Tabs in this order with the groups and split views they are in, showing tab `active`.
    pub(crate) fn new(tabs: Vec<Tab>, groups: Vec<Group>, active: usize, mut splits: SplitViews) -> Self {
        let strip = TabStrip::new(tabs, groups, active, &splits);
        splits.prune(strip.tabs());
        Self {
            strip,
            splits,
            closed: ClosedTabs::default(),
            bar: TabBar::default(),
            changed: false,
            confirm_close: false,
        }
    }

    pub(crate) fn strip(&self) -> &TabStrip {
        &self.strip
    }

    /// The order for a change that keeps every split view whole (activate, move, a tab's own state).
    pub(crate) fn strip_mut(&mut self) -> &mut TabStrip {
        &mut self.strip
    }

    pub(crate) fn splits(&self) -> &SplitViews {
        &self.splits
    }

    pub(crate) fn bar(&self) -> &TabBar {
        &self.bar
    }

    pub(crate) fn bar_mut(&mut self) -> &mut TabBar {
        &mut self.bar
    }

    /// The bar with what it reads for its layout.
    pub(crate) fn bar_with(&mut self) -> (&mut TabBar, &TabStrip, &SplitViews) {
        (&mut self.bar, &self.strip, &self.splits)
    }

    /// The group use cases (they change only the order).
    pub(crate) fn grouping(&mut self) -> Grouping<'_> {
        Grouping::new(&mut self.strip, &self.splits)
    }

    /// The tab shown beside the active one: the other half of its split view.
    pub(crate) fn other_half(&self) -> Option<usize> {
        self.splits.partner(self.strip.tabs(), self.strip.active())
    }

    /// The tabs on screen: the active one and the other half of its split view.
    pub(crate) fn shown_tabs(&self) -> impl Iterator<Item = &Tab> {
        let partner = self.other_half().map(|i| &self.strip.tabs()[i]);
        std::iter::once(self.strip.active_tab()).chain(partner)
    }

    /// The lists on screen: the active tab's and its other half's.
    pub(crate) fn shown_lists(&self) -> impl Iterator<Item = &gpui::Entity<crate::list::FileList>> {
        let partner = self.other_half().and_then(|i| self.strip.tabs()[i].content().list());
        self.strip.active_tab().content().list().into_iter().chain(partner)
    }

    /// The panes of [`Self::shown_lists`].
    pub(crate) fn shown_panes(&self) -> impl Iterator<Item = &gpui::Entity<crate::list::ListPane>> {
        let partner = self.other_half().and_then(|i| self.strip.tabs()[i].content().pane());
        self.strip.active_tab().content().pane().into_iter().chain(partner)
    }

    /// Where the groups stand.
    pub(crate) fn places(&self) -> GroupPlaces<'_> {
        GroupPlaces::new(self.strip.tabs(), self.strip.groups(), &self.splits)
    }

    pub(crate) fn can_reopen(&self) -> bool {
        self.closed.can_reopen()
    }

    pub(crate) fn confirm_close(&self) -> bool {
        self.confirm_close
    }

    pub(crate) fn set_confirm_close(&mut self, confirm: bool) {
        self.confirm_close = confirm;
    }

    /// A tab's own state changed: the session should be saved.
    pub(crate) fn mark_changed(&mut self) {
        self.changed = true;
    }

    /// Whether anything changed since the last call.
    pub(crate) fn take_changed(&mut self) -> bool {
        let strip = self.strip.take_changed();
        std::mem::take(&mut self.changed) | strip
    }

    /// Opens the tab `open` asks for (`TabStrip::open`); returns its index.
    pub(crate) fn open(&mut self, open: OpenTab) -> usize {
        self.strip.open(open, &self.splits)
    }

    /// Closes tab `index` and remembers it for "Reopen closed tab"; returns false if it was the last tab (the window
    /// should close instead). Closing the focused half of a split view shows the other half.
    pub(crate) fn close(&mut self, index: usize) -> bool {
        let Some(tab) = self.strip.tabs().get(index).filter(|_| self.strip.tabs().len() > 1) else { return false };
        let state = records::tab_state(tab, None);
        let group = self.strip.group_of(index).map(TabGroup::from);
        let show = self.splits.partner(self.strip.tabs(), index).filter(|_| index == self.strip.active());
        if self.strip.close(index, show, &self.splits).is_none() {
            return false;
        }
        self.splits.prune(self.strip.tabs());
        self.closed.push(ClosedTab { state, index, group });
        true
    }

    /// Closes the tabs `ids` (the last tab of the window always stays).
    pub(crate) fn close_many(&mut self, ids: &[TabId]) {
        for id in ids.iter().rev() {
            if let Some(i) = self.strip.position_of(*id) {
                self.close(i);
            }
        }
    }

    /// Reopens the most recently closed tab where it was, in its group (recreated if it is gone).
    pub(crate) fn reopen_closed(&mut self) {
        let Some(closed) = self.closed.reopen() else { return };
        let Some(tab) = records::tab_from_state(closed.state) else { return };
        self.strip.reopen(tab, closed.index, closed.group.map(Group::from), &self.splits);
    }

    /// Pins or unpins tab `index`; a pinned tab leaves its split view.
    pub(crate) fn set_pin(&mut self, index: usize, pin: PinState) {
        self.strip.set_pin(index, pin, &self.splits);
        self.splits.prune(self.strip.tabs());
    }

    /// Splits tab `index`: a new tab for `place` opens right of it as the other half (focused); a pinned tab is
    /// unpinned first. Returns the new tab's index (`None`: already split).
    pub(crate) fn split(&mut self, index: usize, place: Place) -> Option<usize> {
        let id = self.strip.tabs().get(index)?.id();
        if self.splits.partner(self.strip.tabs(), index).is_some() {
            return None;
        }
        self.strip.set_pin(index, PinState::Unpinned, &self.splits);
        let left = self.strip.position_of(id)?;
        let group = self.strip.tabs()[left].group().cloned();
        let new = self.strip.open(OpenTab::new(place).at(left + 1).in_group(group).behind(), &self.splits);
        let new_id = self.strip.tabs()[new].id();
        self.splits.link(id, new_id, SplitRatio::default());
        self.strip.normalize(&self.splits);
        let at = self.strip.position_of(new_id)?;
        self.strip.activate(at);
        Some(at)
    }

    /// Pairs tab `a` with tab `b`: `b` moves beside `a` onto half `b_half` into `a`'s group, and the two become a
    /// split view showing `a`. Split views either was in end first; both are unpinned. Returns `a`'s new index
    /// (`None`: the same tab or a tab that is gone).
    pub(crate) fn pair_with(&mut self, a: usize, b: usize, b_half: Half) -> Option<usize> {
        let tabs = self.strip.tabs();
        if a == b || a >= tabs.len() || b >= tabs.len() {
            return None;
        }
        let (a_id, b_id) = (tabs[a].id(), tabs[b].id());
        for id in [a_id, b_id] {
            self.splits.unlink(id);
            let i = self.strip.position_of(id)?;
            self.strip.set_pin(i, PinState::Unpinned, &self.splits);
        }
        // `move_tabs` counts without the moved tab.
        let (at_a, at_b) = (self.strip.position_of(a_id)?, self.strip.position_of(b_id)?);
        let at = if at_b < at_a { at_a - 1 } else { at_a };
        self.strip.move_tabs(&[b_id], if b_half == Half::Left { at } else { at + 1 });
        let group = self.strip.tabs()[self.strip.position_of(a_id)?].group().cloned();
        let b = self.strip.position_of(b_id)?;
        self.strip.tab_mut(b).set_group(group);
        self.splits.link_on(b_id, b_half, a_id, SplitRatio::default());
        self.strip.normalize(&self.splits);
        let a = self.strip.position_of(a_id)?;
        self.strip.activate(a);
        self.strip.mark_changed();
        Some(a)
    }

    /// Ends tab `index`'s split view: both tabs stay, side by side.
    pub(crate) fn separate(&mut self, index: usize) {
        let Some(tab) = self.strip.tabs().get(index) else { return };
        if self.splits.partner(self.strip.tabs(), index).is_some() && self.splits.unlink(tab.id()) {
            self.changed = true;
        }
    }

    /// Sets the share of the width the left half of tab `index`'s split view takes.
    pub(crate) fn set_split_ratio(&mut self, index: usize, ratio: SplitRatio) {
        if self.splits.set_ratio(self.strip.tabs(), index, ratio) {
            self.changed = true;
        }
    }

    /// Ends the drag at release: a drop in the bar is run here.
    pub(crate) fn release_drag(&mut self) -> Option<DragEnd> {
        Some(match self.bar.finish_drag(&self.strip, &self.splits)? {
            DragFinish::Drop(request) => self.drop_tabs(request).map_or(DragEnd::InBar, DragEnd::NewGroup),
            DragFinish::End(end) => end,
        })
    }

    /// Moves the dropped tabs to their slot; a single tab or a split view joins or leaves groups by where it lands.
    /// A half dragged alone leaves its split view, unless it is dropped back where it was. Dropped onto a tab they
    /// form a new group with it (returned).
    fn drop_tabs(&mut self, request: DropRequest) -> Option<GroupId> {
        let active_id = self.strip.active_tab().id();
        match request {
            DropRequest::Group { ids, to } => {
                self.strip.move_tabs(&ids, to);
                self.strip.normalize(&self.splits);
                None
            }
            DropRequest::Onto { ids, target, half } => {
                if half.is_some() {
                    self.splits.unlink(*ids.first()?);
                }
                let new_group = self.grouping().group_onto(&ids, target);
                self.show_dropped(&ids, active_id);
                new_group
            }
            DropRequest::Between { ids, to, group, half } => {
                let &first = ids.first()?;
                let ratio = self.splits.ratio_of(first).unwrap_or_default();
                if half.is_some() {
                    self.splits.unlink(first);
                }
                self.strip.move_tabs(&ids, to);
                if let Some(half) = half {
                    self.rejoin_if_back(first, half, ratio);
                }
                if let Some(i) = self.strip.position_of(first) {
                    self.strip.tab_mut(i).set_group(group);
                }
                self.strip.normalize(&self.splits);
                self.show_dropped(&ids, active_id);
                None
            }
        }
    }

    /// The dragged tab is shown; of a dragged split view, the half that was focused (else its left half).
    fn show_dropped(&mut self, ids: &[TabId], active_id: TabId) {
        let shown = if ids.contains(&active_id) { active_id } else { ids[0] };
        if let Some(i) = self.strip.position_of(shown) {
            self.strip.activate(i);
        }
    }

    /// A half dropped back beside its other half, on the same side and in the same group: the split view stays.
    fn rejoin_if_back(&mut self, id: TabId, half: DraggedHalf, ratio: SplitRatio) {
        let DraggedHalf { other, was } = half;
        let (Some(i), Some(j)) = (self.strip.position_of(id), self.strip.position_of(other)) else { return };
        let (left, right) = was.sides(i, j);
        let back = right == left + 1;
        let free = self.splits.partner_id(id).is_none() && self.splits.partner_id(other).is_none();
        let tabs = self.strip.tabs();
        if back && free && tabs[i].group() == tabs[j].group() {
            self.splits.link_on(id, was, other, ratio);
        }
    }

    /// Removes the tabs `ids` and returns them as a bundle (moving them to another window). A group goes along
    /// with its name and color when all its tabs move – a dragged group, or a tab that is its group's only member;
    /// a tab leaving a group that keeps other tabs leaves the group. A group without tabs stays.
    pub(crate) fn take_bundle(&mut self, ids: &[TabId]) -> TabBundle {
        let strip = &self.strip;
        let moving = |g: &&Group| {
            let span = strip.group_span(&g.id);
            !span.is_empty() && strip.tabs()[span].iter().all(|t| ids.contains(&t.id()))
        };
        let groups: Vec<TabGroup> = strip.groups().all().iter().filter(moving).map(TabGroup::from).collect();
        self.strip.groups_mut().retain(|g| !groups.iter().any(|m| m.id == g.id));
        let taken = self.strip.take(ids, &self.splits);
        let mut tabs = records::tab_states(&taken, &self.splits, None);
        self.splits.prune(self.strip.tabs());
        for tab in &mut tabs {
            if tab.group_id.as_ref().is_some_and(|gid| !groups.iter().any(|g| &g.id == gid)) {
                tab.group_id = None;
            }
        }
        let results = records::compare_results(&tabs);
        let tabs = (tabs.into_iter().zip(&taken))
            .map(|(state, tab)| MovingTab { state, here: Some(records::tab_here(tab)) })
            .collect();
        TabBundle { tabs, groups, active: 0, results }
    }

    /// Inserts the tabs of `bundle` at `at` and shows the bundle's active one (a loaded tab session shows the tab
    /// that was active when it was saved). Groups keep their id when this window has no group with that id, else
    /// the tabs join the existing group. Returns the new tabs' ids in the bundle's order.
    pub(crate) fn insert_bundle(&mut self, bundle: TabBundle, at: usize) -> Vec<TabId> {
        let at = at.min(self.strip.tabs().len());
        // The compare views' results stay held until the tabs have taken them.
        let TabBundle { tabs, groups, active, results: _held } = bundle;
        for group in groups {
            let mut group = Group::from(group);
            // A group without tabs keeps its place among the inserted tabs.
            let inserted = group.slot.map_or(tabs.len(), |s| s.at.min(tabs.len()));
            group.slot = Some(super::group::GroupSlot { at: inserted + at, after: None });
            self.strip.groups_mut().add(group);
        }
        let restored = records::tabs_from_states(tabs, active);
        let shown = restored.tabs.get(restored.active).map(Tab::id);
        let ids = restored.tabs.iter().map(Tab::id).collect();
        self.splits.extend(restored.splits);
        self.strip.insert(at, restored.tabs, shown, &self.splits);
        ids
    }
}
