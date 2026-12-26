//! Navigation history per tab (back / forward) with its steps ([`HistoryStep`]: a place, or the results of a search
//! typed into the search box), the recent folders and the recently opened files.

use filemar_fs::path::{ItemPath, PathCase, Place};
use filemar_fs::transfer::{Follower, Move};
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

/// Whether going somewhere leads on or back to where the user came from, as the change on the screen shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heading {
    Deeper,
    Back,
}

impl HistoryDirection {
    /// A step back goes back, whatever lies there.
    pub fn heading(self) -> Heading {
        match self {
            HistoryDirection::Back => Heading::Back,
            HistoryDirection::Forward => Heading::Deeper,
        }
    }
}

impl Heading {
    /// The way from `from` to `to`: back to a folder above it, or from a search's results to the folder searched
    /// below; everything else leads deeper. `None` for the same step.
    pub fn between(from: &HistoryStep, to: &HistoryStep, case: PathCase) -> Option<Heading> {
        if from.same(to, case) {
            return None;
        }
        let mut above = std::iter::successors(Some(from.place().clone()), |place| place.parent(true));
        Some(match to {
            HistoryStep::Place(to) if above.any(|place| place.same(to, case)) => Heading::Back,
            HistoryStep::Place(_) | HistoryStep::Search(_) => Heading::Deeper,
        })
    }
}

/// One step of a tab's history: a place it showed, or the results of a search typed into its search box.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HistoryStep {
    Place(Place),
    Search(SearchStep),
}

/// A search typed into the search box, as a step of the history: what it looked for, how, and below which folder.
/// Its results are not part of it: a list may still hold them, or searches again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchStep {
    /// The folder searched below.
    pub folder: Place,
    pub scope: SearchScope,
    /// The text as typed.
    pub query: String,
}

/// How a typed search looks: by name below the folder, or for files containing the text (in the folder, and with
/// `subfolders` below it).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SearchScope {
    Names,
    Contents { subfolders: bool },
}

impl SearchStep {
    /// Whether `other` is the same search: the same text in the same scope below the same folder.
    pub fn same(&self, other: &SearchStep, case: PathCase) -> bool {
        self.scope == other.scope && self.query == other.query && self.folder.same(&other.folder, case)
    }
}

impl HistoryStep {
    /// The place the tab shows on this step: the place itself, or the folder searched below.
    pub fn place(&self) -> &Place {
        match self {
            HistoryStep::Place(place) => place,
            HistoryStep::Search(search) => &search.folder,
        }
    }

    /// Whether this is the same step as `other`: the same place, or the same search below the same folder.
    pub fn same(&self, other: &HistoryStep, case: PathCase) -> bool {
        match (self, other) {
            (HistoryStep::Place(a), HistoryStep::Place(b)) => a.same(b, case),
            (HistoryStep::Search(a), HistoryStep::Search(b)) => a.same(b, case),
            (HistoryStep::Place(_), HistoryStep::Search(_)) | (HistoryStep::Search(_), HistoryStep::Place(_)) => false,
        }
    }
}

impl Follower for HistoryStep {
    fn after(&self, step: &Move<ItemPath>, case: PathCase) -> Option<Self> {
        match self {
            HistoryStep::Place(place) => place.after(step, case).map(HistoryStep::Place),
            HistoryStep::Search(search) => {
                let folder = search.folder.after(step, case)?;
                Some(HistoryStep::Search(SearchStep { folder, ..search.clone() }))
            }
        }
    }
}

/// Most recent entries kept per direction.
const MAX_HISTORY: usize = 100;
/// Recent places kept.
pub(crate) const MAX_RECENT: usize = 50;

/// The steps a tab can go back and forward to. In `session.json` each place is its text form; an entry this version
/// does not read (a saved search stored by its name) is left out. A search's step is not kept there: its results are
/// gone after a restart, and the step before it is always the folder it searched below.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct History {
    /// Most recent last.
    #[serde(with = "places")]
    back: VecDeque<HistoryStep>,
    /// Next forward step last.
    #[serde(with = "places")]
    forward: VecDeque<HistoryStep>,
}

/// The steps of one direction in `session.json`: the places' text forms, without the searches.
mod places {
    use super::{HistoryStep, Place};
    use serde::{Deserializer, Serializer};
    use std::collections::VecDeque;

    pub(super) fn serialize<S: Serializer>(steps: &VecDeque<HistoryStep>, s: S) -> Result<S::Ok, S::Error> {
        let places: Vec<&Place> = steps
            .iter()
            .filter_map(|step| match step {
                HistoryStep::Place(place) => Some(place),
                HistoryStep::Search(_) => None,
            })
            .collect();
        crate::store::text::entries::serialize(&places, s)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<VecDeque<HistoryStep>, D::Error> {
        let places: Vec<Place> = crate::store::text::entries::deserialize(d)?;
        Ok(places.into_iter().map(HistoryStep::Place).collect())
    }
}

impl History {
    pub fn has_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn has_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    /// The steps `direction` would go, the nearest first.
    pub fn nearest(&self, direction: HistoryDirection) -> impl Iterator<Item = &HistoryStep> {
        let steps = match direction {
            HistoryDirection::Back => &self.back,
            HistoryDirection::Forward => &self.forward,
        };
        steps.iter().rev()
    }

    /// Items were renamed or moved by `moves`, those of one folder at once ([`Move::follow`]): the entries naming them
    /// or a folder below them follow.
    pub fn follow(&mut self, moves: &[Move<ItemPath>], case: PathCase) {
        for entry in self.back.iter_mut().chain(&mut self.forward) {
            if let Some(new) = Move::follow(moves, entry, case) {
                *entry = new;
            }
        }
    }

    /// The search `search` was left for the folder it searched below (its text was cleared): like the search box of
    /// a system file manager, that is a step back when the folder is the step before it, so Forward shows the
    /// results again; otherwise it is a step of its own.
    pub fn left_search(&mut self, search: &SearchStep, case: PathCase) {
        let folder = HistoryStep::Place(search.folder.clone());
        if self.back.back().is_some_and(|before| before.same(&folder, case)) {
            self.back.pop_back();
            self.forward.push_back(HistoryStep::Search(search.clone()));
        } else {
            self.navigated(Some(&HistoryStep::Search(search.clone())), &folder, case);
        }
    }

    /// Records leaving `from` (none: the tab showed nothing before) for `to`. Navigating to the same step records
    /// nothing.
    pub fn navigated(&mut self, from: Option<&HistoryStep>, to: &HistoryStep, case: PathCase) {
        let Some(from) = from.filter(|from| !from.same(to, case)) else { return };
        self.back.push_back(from.clone());
        if self.back.len() > MAX_HISTORY {
            self.back.pop_front();
        }
        self.forward.clear();
    }

    /// Target of one step in `direction` from `current`, or `None`; `current` becomes a step the other way.
    pub fn go(&mut self, direction: HistoryDirection, current: HistoryStep) -> Option<HistoryStep> {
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
