//! Split views (like Firefox and Chrome): two tabs shown side by side. Each half is a full tab (folder, history,
//! view, sort, filter, shells); the pair stands together in the bar, the left half first (the one that stands
//! first), both in the same group, never pinned – the strip keeps that order. The focused half is the strip's active
//! tab; the other half is shown beside it. Pairs are kept by tab id, with the share of the width the left half takes.
//! The window's workspace asks this part which half a tab is in (`Tabs::splits`); it answers from the order of the
//! tabs it is given (`tabs`, left to right).

use super::order;
use super::tab::{Tab, TabId};
use filemar_core::session::SPLIT_RATIO;

/// The narrowest a half gets, as a share of the pair's width.
const MIN_RATIO: f32 = 0.15;

/// One of the two halves of a split view (also the two lists being compared).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Half {
    Left,
    Right,
}

impl Half {
    /// Which of the pair `(left, right)` `index` is (`None`: neither).
    pub(crate) fn of<T: PartialEq>(index: T, (left, right): (T, T)) -> Option<Half> {
        if index == left {
            Some(Half::Left)
        } else if index == right {
            Some(Half::Right)
        } else {
            None
        }
    }

    /// The other half.
    pub(crate) fn other(self) -> Half {
        match self {
            Half::Left => Half::Right,
            Half::Right => Half::Left,
        }
    }

    /// The parts of a pair `(left, right)` as (this half's, the other half's).
    pub(crate) fn split<T>(self, (left, right): (T, T)) -> (T, T) {
        match self {
            Half::Left => (left, right),
            Half::Right => (right, left),
        }
    }

    /// `this` on this half and `other` on the other one, as `(left, right)`.
    pub(crate) fn sides<T>(self, this: T, other: T) -> (T, T) {
        self.split((this, other))
    }
}

/// The two tabs of a split view, by id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SplitPair {
    pub(crate) left: TabId,
    pub(crate) right: TabId,
}

impl SplitPair {
    /// The tab of half `half`.
    pub(crate) fn tab(self, half: Half) -> TabId {
        match half {
            Half::Left => self.left,
            Half::Right => self.right,
        }
    }

    /// Both tabs, left first.
    pub(crate) fn both(self) -> [TabId; 2] {
        [self.left, self.right]
    }
}

#[derive(Clone, Copy, Debug)]
struct Pair {
    a: TabId,
    b: TabId,
    /// Share of the pair's width its left half takes.
    ratio: f32,
}

impl Pair {
    fn has(&self, id: TabId) -> bool {
        self.a == id || self.b == id
    }
}

#[derive(Default)]
pub(crate) struct SplitViews {
    pairs: Vec<Pair>,
}

impl SplitViews {
    /// Pairs of tab ids with the share of the left half (a share of 0 or less is the default).
    pub(super) fn new(links: impl IntoIterator<Item = (TabId, TabId, f32)>) -> Self {
        let mut views = Self::default();
        for (a, b, ratio) in links {
            views.link(a, b, if ratio > 0.0 { ratio } else { SPLIT_RATIO });
        }
        views
    }

    /// The id of the tab paired with tab `id`.
    pub(crate) fn partner_id(&self, id: TabId) -> Option<TabId> {
        let pair = self.pairs.iter().find(|p| p.has(id))?;
        Some(if pair.a == id { pair.b } else { pair.a })
    }

    /// The other half of tab `index`'s split view (it stands beside it; neither half is pinned).
    pub(crate) fn partner(&self, tabs: &[Tab], index: usize) -> Option<usize> {
        let tab = tabs.get(index).filter(|t| !t.pinned())?;
        let id = self.partner_id(tab.id())?;
        [index.wrapping_sub(1), index + 1]
            .into_iter()
            .find(|&j| tabs.get(j).is_some_and(|t| t.id() == id && !t.pinned()))
    }

    /// The split view tab `index` is in: (left, right).
    pub(crate) fn pair_of(&self, tabs: &[Tab], index: usize) -> Option<(usize, usize)> {
        let other = self.partner(tabs, index)?;
        Some((index.min(other), index.max(other)))
    }

    /// The half of a split view tab `index` is (`None`: it is in none).
    pub(crate) fn half_of(&self, tabs: &[Tab], index: usize) -> Option<Half> {
        Half::of(index, self.pair_of(tabs, index)?)
    }

    /// Share of the width the left half of tab `index`'s split view takes.
    pub(crate) fn ratio(&self, tabs: &[Tab], index: usize) -> f32 {
        self.pair_of(tabs, index).and_then(|(left, _)| self.ratio_of(tabs[left].id())).unwrap_or(SPLIT_RATIO)
    }

    /// Share of the width of the pair tab `id` is in (`None`: it is in none).
    pub(super) fn ratio_of(&self, id: TabId) -> Option<f32> {
        self.pairs.iter().find(|p| p.has(id)).map(|p| p.ratio)
    }

    /// Sets the share of the left half of tab `index`'s split view; returns whether there is one.
    pub(super) fn set_ratio(&mut self, tabs: &[Tab], index: usize, ratio: f32) -> bool {
        let Some((left, _)) = self.pair_of(tabs, index) else { return false };
        let id = tabs[left].id();
        let Some(pair) = self.pairs.iter_mut().find(|p| p.has(id)) else { return false };
        pair.ratio = ratio.clamp(MIN_RATIO, 1.0 - MIN_RATIO);
        true
    }

    /// Pairs tab `id`, standing on `half`, with tab `other` (see [`Self::link`]).
    pub(super) fn link_on(&mut self, id: TabId, half: Half, other: TabId, ratio: f32) {
        let (a, b) = half.sides(id, other);
        self.link(a, b, ratio);
    }

    /// Pairs tabs `a` and `b`, the left half taking `ratio` of the width (ending the pairs either was in).
    pub(super) fn link(&mut self, a: TabId, b: TabId, ratio: f32) {
        self.pairs.retain(|p| !p.has(a) && !p.has(b));
        if a != b {
            self.pairs.push(Pair { a, b, ratio });
        }
    }

    /// Ends the split view tab `id` is in; returns whether there was one.
    pub(super) fn unlink(&mut self, id: TabId) -> bool {
        let before = self.pairs.len();
        self.pairs.retain(|p| !p.has(id));
        self.pairs.len() != before
    }

    /// Takes over the pairs of `other` (tabs inserted from a bundle).
    pub(super) fn extend(&mut self, other: SplitViews) {
        self.pairs.extend(other.pairs);
    }

    /// Ends the pairs that lost a half: a tab that is gone or pinned.
    pub(super) fn prune(&mut self, tabs: &[Tab]) {
        let valid = |id: TabId| order::position_of(tabs, id).is_some_and(|i| !tabs[i].pinned());
        self.pairs.retain(|p| valid(p.a) && valid(p.b));
    }
}
