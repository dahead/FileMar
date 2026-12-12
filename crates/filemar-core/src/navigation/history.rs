//! Navigation history per tab (back / forward), the recent folders and the recently opened files.

use filemar_fs::path::{ItemPath, PathCase, Place};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::VecDeque;
use std::fmt::Display;
use std::str::FromStr;

/// Which way a tab moves through its history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryDirection {
    Back,
    Forward,
}

/// Most recent entries kept per direction.
const MAX_HISTORY: usize = 100;
/// Recent places kept.
pub(crate) const MAX_RECENT: usize = 50;

/// The places a tab can go back and forward to. In `session.json` each is its text form; an entry this version
/// does not read (a saved search stored by its name) is left out.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct History {
    /// Most recent last.
    #[serde(with = "crate::store::text::entries")]
    back: VecDeque<Place>,
    /// Next forward step last.
    #[serde(with = "crate::store::text::entries")]
    forward: VecDeque<Place>,
}

impl History {
    pub fn has_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn has_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    /// The steps `direction` would go, the nearest first.
    pub fn nearest(&self, direction: HistoryDirection) -> impl Iterator<Item = &Place> {
        let steps = match direction {
            HistoryDirection::Back => &self.back,
            HistoryDirection::Forward => &self.forward,
        };
        steps.iter().rev()
    }

    /// The item `from` was renamed or moved to `to`: the entries naming it or a folder below it follow.
    pub fn moved(&mut self, from: &ItemPath, to: &ItemPath, case: PathCase) {
        for entry in self.back.iter_mut().chain(&mut self.forward) {
            if let Some(new) = entry.rebased(from, to, case) {
                *entry = new;
            }
        }
    }

    /// Records leaving `from` (none: the tab showed nothing before) for `to`. Navigating to the same place records
    /// nothing.
    pub fn navigated(&mut self, from: Option<&Place>, to: &Place, case: PathCase) {
        let Some(from) = from.filter(|from| !from.same(to, case)) else { return };
        self.back.push_back(from.clone());
        if self.back.len() > MAX_HISTORY {
            self.back.pop_front();
        }
        self.forward.clear();
    }

    /// Target of one step in `direction` from `current`, or `None`; `current` becomes a step the other way.
    pub fn go(&mut self, direction: HistoryDirection, current: Place) -> Option<Place> {
        let (from, to) = match direction {
            HistoryDirection::Back => (&mut self.back, &mut self.forward),
            HistoryDirection::Forward => (&mut self.forward, &mut self.back),
        };
        let target = from.pop_back()?;
        to.push_back(current);
        Some(target)
    }
}

/// What a recent list holds: an entry that names the same thing as another under the path case replaces it.
pub trait RecentEntry: Clone + Display + FromStr {
    fn same_as(&self, other: &Self, case: PathCase) -> bool;
}

impl RecentEntry for Place {
    fn same_as(&self, other: &Place, case: PathCase) -> bool {
        self.same(other, case)
    }
}

impl RecentEntry for ItemPath {
    fn same_as(&self, other: &ItemPath, case: PathCase) -> bool {
        self.same(other, case)
    }
}

/// Recently visited entries, newest first, without duplicates. In `session.json` a list of their texts; an entry
/// this version does not read is left out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recent<T>(Vec<T>);

/// The folders (and other places) visited last.
pub type RecentPlaces = Recent<Place>;
/// The files opened from filemar last (on this computer or a server).
pub type RecentFiles = Recent<ItemPath>;

impl<T> Default for Recent<T> {
    fn default() -> Self {
        Recent(Vec::new())
    }
}

impl<T: RecentEntry> Recent<T> {
    /// The entries, newest first.
    /// Forgets every entry.
    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.0.iter()
    }

    pub fn visit(&mut self, entry: T, case: PathCase) {
        self.0.retain(|e| !e.same_as(&entry, case));
        self.0.insert(0, entry);
        self.0.truncate(MAX_RECENT);
    }

    /// Up to `n` entries, without `current`.
    pub fn menu<'a>(&'a self, current: Option<&'a T>, n: usize, case: PathCase) -> impl Iterator<Item = &'a T> {
        self.0.iter().filter(move |e| current.is_none_or(|c| !e.same_as(c, case))).take(n)
    }
}

impl<T: Display> Serialize for Recent<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        crate::store::text::entries::serialize(&self.0, s)
    }
}

impl<'de, T: FromStr> Deserialize<'de> for Recent<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        crate::store::text::entries::deserialize(d).map(Recent)
    }
}
