//! Split views (like Firefox and Chrome): two tabs shown side by side. Each half is a full tab (folder, history,
//! view, sort, filter, shells); the pair stands together in the bar, the left half first, both in the same group,
//! never pinned. [`Tabs::active`] is the focused half; the other half is shown beside it. The share of the width
//! the left half takes belongs to the pair and lives on the left tab.

use super::{Tab, Tabs};
use filemar_core::session::SPLIT_RATIO;
use std::path::PathBuf;

/// The narrowest a half gets, as a share of the pair's width.
const MIN_RATIO: f32 = 0.15;

impl Tabs {
    /// The other half of tab `index`'s split view.
    pub(crate) fn partner(&self, index: usize) -> Option<usize> {
        let id = self.tabs.get(index)?.split?;
        [index.wrapping_sub(1), index + 1].into_iter().find(|&j| self.tabs.get(j).is_some_and(|t| t.id == id))
    }

    /// The split view tab `index` is in: (left, right).
    pub(crate) fn pair_of(&self, index: usize) -> Option<(usize, usize)> {
        let other = self.partner(index)?;
        Some((index.min(other), index.max(other)))
    }

    /// The tabs that go together with tab `index` into or out of a group: it and the other half of its split view,
    /// left half first.
    pub(super) fn unit_ids(&self, index: usize) -> Vec<u64> {
        match self.pair_of(index) {
            Some((left, right)) => vec![self.tabs[left].id, self.tabs[right].id],
            None => vec![self.tabs[index].id],
        }
    }

    /// Index range of what a group moves past at tab `index`: the whole group the tab is in, else its split view, else
    /// the tab alone.
    pub(super) fn unit_span(&self, index: usize) -> std::ops::Range<usize> {
        if let Some(g) = self.tabs[index].group.as_deref() {
            return self.group_span(g);
        }
        self.pair_of(index).map_or(index..index + 1, |(left, right)| left..right + 1)
    }

    /// The shown tab's other half (the tab shown beside the active one).
    pub(crate) fn active_partner(&self) -> Option<usize> {
        self.partner(self.active)
    }

    /// The active tab is the right half of a split view.
    pub(crate) fn active_is_right(&self) -> bool {
        self.pair_of(self.active).is_some_and(|(_, right)| right == self.active)
    }

    /// Share of the width the left half of tab `index`'s split view takes.
    pub(crate) fn split_ratio(&self, index: usize) -> f32 {
        self.pair_of(index).map_or(SPLIT_RATIO, |(left, _)| self.tabs[left].split_ratio)
    }

    pub(crate) fn set_split_ratio(&mut self, index: usize, ratio: f32) {
        if let Some((left, _)) = self.pair_of(index) {
            self.tabs[left].split_ratio = ratio.clamp(MIN_RATIO, 1.0 - MIN_RATIO);
            self.changed = true;
        }
    }

    /// Splits tab `index`: a new tab for `path` opens right of it as the other half (focused); a pinned tab is
    /// unpinned first. Returns the new tab's index (`None`: already split).
    pub(crate) fn split(&mut self, index: usize, path: PathBuf) -> Option<usize> {
        if index >= self.tabs.len() || self.partner(index).is_some() {
            return None;
        }
        self.set_pinned(index, false);
        let left = self.tabs.iter().position(|t| t.id == self.tabs[index].id).unwrap_or(index);
        let mut tab = Tab::new(path);
        tab.group = self.tabs[left].group.clone();
        tab.split = Some(self.tabs[left].id);
        let id = tab.id;
        self.tabs[left].split = Some(id);
        self.tabs[left].split_ratio = SPLIT_RATIO;
        self.tabs.insert(left + 1, tab);
        if self.active > left {
            self.active += 1;
        }
        self.normalize();
        let at = self.position_of(id)?;
        self.activate(at);
        self.changed = true;
        Some(at)
    }

    /// Pairs tab `a` with tab `b`: `b` moves beside `a` (right of it, or left with `b_left`) into `a`'s group, and the
    /// two become a split view showing `a`. Split views either was in end first; both are unpinned. Returns `a`'s
    /// new index (`None`: the same tab or a tab that is gone).
    pub(crate) fn pair_with(&mut self, a: usize, b: usize, b_left: bool) -> Option<usize> {
        if a == b || a >= self.tabs.len() || b >= self.tabs.len() {
            return None;
        }
        let (a_id, b_id) = (self.tabs[a].id, self.tabs[b].id);
        for id in [a_id, b_id] {
            let i = self.position_of(id)?;
            self.separate(i);
            self.set_pinned(i, false);
        }
        let mut moved = self.tabs.remove(self.position_of(b_id)?);
        let at = self.position_of(a_id)?;
        moved.group = self.tabs[at].group.clone();
        moved.split = Some(a_id);
        self.tabs[at].split = Some(b_id);
        let (left, at_b) = if b_left { (b_id, at) } else { (a_id, at + 1) };
        self.tabs.insert(at_b, moved);
        if let Some(l) = self.position_of(left) {
            self.tabs[l].split_ratio = SPLIT_RATIO;
        }
        self.normalize();
        let a = self.position_of(a_id)?;
        self.activate(a);
        self.changed = true;
        Some(a)
    }

    /// Ends tab `index`'s split view: both tabs stay, side by side.
    pub(crate) fn separate(&mut self, index: usize) {
        let Some((left, right)) = self.pair_of(index) else { return };
        self.tabs[left].split = None;
        self.tabs[right].split = None;
        self.changed = true;
    }

    /// Keeps split views whole: both halves know each other, are not pinned, stand side by side (the right half
    /// right behind the left one) and share the left half's group. Called by [`Tabs::normalize`] after the groups
    /// were gathered.
    pub(super) fn normalize_splits(&mut self) {
        let n = self.tabs.len();
        for i in 0..n {
            let Some(id) = self.tabs[i].split else { continue };
            let own = self.tabs[i].id;
            let mutual = self.tabs.iter().any(|t| t.id == id && t.split == Some(own) && !t.pinned);
            if !mutual || self.tabs[i].pinned || id == own {
                self.tabs[i].split = None;
            }
        }
        let mut i = 0;
        while i < self.tabs.len() {
            let Some(id) = self.tabs[i].split else {
                i += 1;
                continue;
            };
            if let Some(j) = self.tabs.iter().position(|t| t.id == id)
                && j > i + 1
            {
                let tab = self.tabs.remove(j);
                self.tabs.insert(i + 1, tab);
            }
            // Here `i` is the left half (a right half is skipped below), so the partner is at `i + 1` now.
            let group = self.tabs[i].group.clone();
            self.tabs[i + 1].group = group;
            i += 2;
        }
    }
}
