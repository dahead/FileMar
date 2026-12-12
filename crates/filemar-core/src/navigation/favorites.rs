//! The favorites: one list of folders and files the navigation pane shows under "Favorites" (Settings →
//! Favorites manages it). Entries can be left out of the pane (kept in the list), and the list is exported to and
//! imported from a plain text file (one path per line).

use super::sidebar::move_entry;
use filemar_fs::listing::ItemKind;
use filemar_fs::path::{ItemPath, PathCase, Place};
use serde::{Deserialize, Serialize};
use std::fmt;

filemar_fs::serial_type!(
    /// A favorite while the app runs (not stored: made when the settings are read).
    pub FavoriteId
);

/// What a favorite points to: a folder (any place a tab can show) or a file (on this computer or a server).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FavoriteTarget {
    Folder(Place),
    File(ItemPath),
}

impl FavoriteTarget {
    pub fn kind(&self) -> ItemKind {
        match self {
            FavoriteTarget::Folder(_) => ItemKind::Folder,
            FavoriteTarget::File(_) => ItemKind::File,
        }
    }

    /// The name the target's folder lists it under; `None` for a drive's root and a virtual place.
    pub fn name(&self) -> Option<&std::ffi::OsStr> {
        match self {
            FavoriteTarget::Folder(place) => place.name(),
            FavoriteTarget::File(path) => path.file_name(),
        }
    }

    /// Whether both name the same item (a file and a folder at one path are one item).
    pub fn same(&self, other: &FavoriteTarget, case: PathCase) -> bool {
        match (self, other) {
            (FavoriteTarget::Folder(a), FavoriteTarget::Folder(b)) => a.same(b, case),
            (FavoriteTarget::File(a), FavoriteTarget::File(b)) => a.same(b, case),
            (FavoriteTarget::Folder(place), FavoriteTarget::File(path))
            | (FavoriteTarget::File(path), FavoriteTarget::Folder(place)) => match (place, path) {
                (Place::Folder(a), ItemPath::Local(b)) => a.same(b, case),
                (Place::Remote(a), ItemPath::Remote(b)) => a == b,
                _ => false,
            },
        }
    }

    /// Where the target is after the item `from` was renamed or moved to `to`; `None` when it is neither `from` nor
    /// below it.
    fn rebased(&self, from: &ItemPath, to: &ItemPath, case: PathCase) -> Option<FavoriteTarget> {
        match self {
            FavoriteTarget::Folder(place) => place.rebased(from, to, case).map(FavoriteTarget::Folder),
            FavoriteTarget::File(path) => path.rebased(from, to, case).map(FavoriteTarget::File),
        }
    }
}

impl fmt::Display for FavoriteTarget {
    /// The path as the favorites file and the export write it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FavoriteTarget::Folder(place) => place.fmt(f),
            FavoriteTarget::File(path) => path.fmt(f),
        }
    }
}

/// One favorite: a folder is stored as its place's text, a file as `{ file = "path" }`, so the navigation pane
/// knows the kind without asking the file system.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Stored", into = "Stored")]
pub struct Favorite {
    id: FavoriteId,
    target: FavoriteTarget,
}

/// A favorite's stored form.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Stored {
    Folder(Place),
    File { file: ItemPath },
}

impl From<Stored> for Favorite {
    fn from(stored: Stored) -> Favorite {
        Favorite::new(match stored {
            Stored::Folder(place) => FavoriteTarget::Folder(place),
            Stored::File { file } => FavoriteTarget::File(file),
        })
    }
}

impl From<Favorite> for Stored {
    fn from(favorite: Favorite) -> Stored {
        match favorite.target {
            FavoriteTarget::Folder(place) => Stored::Folder(place),
            FavoriteTarget::File(file) => Stored::File { file },
        }
    }
}

impl Favorite {
    pub fn new(target: FavoriteTarget) -> Self {
        Favorite { id: FavoriteId::new(), target }
    }

    pub fn id(&self) -> FavoriteId {
        self.id
    }

    pub fn target(&self) -> &FavoriteTarget {
        &self.target
    }

    pub fn kind(&self) -> ItemKind {
        self.target.kind()
    }

    pub fn is_file(&self) -> bool {
        matches!(self.target, FavoriteTarget::File(_))
    }
}

/// Where a new favorite goes in the list (several added at one slot keep their order).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FavoriteSlot {
    /// In front of this favorite.
    Before(FavoriteId),
    /// Behind the last one.
    End,
}

/// The ordered list of favorites (no item twice, can be reordered) and the ones the navigation pane leaves out. In
/// the settings file two keys: `favorites` and `hidden_favorites` (the left-out ones' paths, in the order they were
/// left out).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "StoredList", into = "StoredList")]
pub struct FavoriteList {
    entries: Vec<Favorite>,
    /// Kept in the order they were hidden; an entry stays hidden while it is in the list.
    hidden: Vec<FavoriteTarget>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct StoredList {
    favorites: Vec<Favorite>,
    hidden_favorites: Vec<String>,
}

impl From<StoredList> for FavoriteList {
    /// A hidden path names the favorite with that text; one that names none is read as a folder's place (and
    /// left out when it names no place).
    fn from(stored: StoredList) -> FavoriteList {
        let hidden = stored
            .hidden_favorites
            .iter()
            .filter_map(|text| match stored.favorites.iter().find(|f| f.target.to_string() == *text) {
                Some(favorite) => Some(favorite.target.clone()),
                None => text.parse().ok().map(FavoriteTarget::Folder),
            })
            .collect();
        FavoriteList { entries: stored.favorites, hidden }
    }
}

impl From<FavoriteList> for StoredList {
    fn from(list: FavoriteList) -> StoredList {
        StoredList { hidden_favorites: list.hidden.iter().map(ToString::to_string).collect(), favorites: list.entries }
    }
}

impl FavoriteList {
    /// The favorites in the navigation pane's order.
    pub fn iter(&self) -> impl Iterator<Item = &Favorite> {
        self.entries.iter()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The favorites the navigation pane shows.
    pub fn shown(&self, case: PathCase) -> impl Iterator<Item = &Favorite> {
        self.entries.iter().filter(move |f| self.is_shown(&f.target, case))
    }

    pub fn get(&self, id: FavoriteId) -> Option<&Favorite> {
        self.entries.iter().find(|f| f.id == id)
    }

    /// Where `target` stands in the list.
    pub fn position(&self, target: &FavoriteTarget, case: PathCase) -> Option<usize> {
        self.entries.iter().position(|f| f.target.same(target, case))
    }

    pub fn contains(&self, target: &FavoriteTarget, case: PathCase) -> bool {
        self.position(target, case).is_some()
    }

    /// Whether the navigation pane shows `target`.
    pub fn is_shown(&self, target: &FavoriteTarget, case: PathCase) -> bool {
        !self.hidden.iter().any(|h| h.same(target, case))
    }

    /// Adds `favorite` at the end unless its item is in the list already; returns whether it was added.
    pub fn add(&mut self, favorite: Favorite, case: PathCase) -> bool {
        self.insert(favorite, FavoriteSlot::End, case)
    }

    /// Adds `favorite` at `slot` unless its item is in the list already; returns whether it was added. A slot in
    /// front of a favorite that is gone is the end.
    pub fn insert(&mut self, favorite: Favorite, slot: FavoriteSlot, case: PathCase) -> bool {
        if self.contains(&favorite.target, case) {
            return false;
        }
        let at = match slot {
            FavoriteSlot::Before(id) => self.index_of(id).unwrap_or(self.entries.len()),
            FavoriteSlot::End => self.entries.len(),
        };
        self.entries.insert(at, favorite);
        true
    }

    /// The favorite of `target`.
    pub fn id_of(&self, target: &FavoriteTarget, case: PathCase) -> Option<FavoriteId> {
        self.entries.iter().find(|f| f.target.same(target, case)).map(|f| f.id)
    }

    /// Removes the entry of `target` (and forgets that it was hidden, so adding it again shows it); returns whether
    /// there was one.
    pub fn remove(&mut self, target: &FavoriteTarget, case: PathCase) -> bool {
        let before = self.entries.len();
        self.entries.retain(|f| !f.target.same(target, case));
        self.hidden.retain(|h| !h.same(target, case));
        self.entries.len() != before
    }

    /// Removes favorite `id`; returns it with its position and whether it was hidden, for [`FavoriteList::restore`].
    pub fn take(&mut self, id: FavoriteId, case: PathCase) -> Option<Removed> {
        let index = self.entries.iter().position(|f| f.id == id)?;
        let hidden = !self.is_shown(&self.entries[index].target, case);
        let favorite = self.entries.remove(index);
        self.hidden.retain(|h| !h.same(&favorite.target, case));
        Some(Removed { favorite, index, hidden })
    }

    /// Puts a removed favorite back where it was, unless its item is in the list again.
    pub fn restore(&mut self, removed: Removed, case: PathCase) {
        if self.contains(&removed.favorite.target, case) {
            return;
        }
        if removed.hidden {
            self.hidden.push(removed.favorite.target.clone());
        }
        self.entries.insert(removed.index.min(self.entries.len()), removed.favorite);
    }

    /// Leaves favorite `id` out of the navigation pane (`shown` false) or shows it again.
    pub fn set_shown(&mut self, id: FavoriteId, shown: bool, case: PathCase) {
        let Some(target) = self.get(id).map(|f| f.target.clone()) else { return };
        self.hidden.retain(|h| !h.same(&target, case));
        if !shown {
            self.hidden.push(target);
        }
    }

    /// Where favorite `id` stands in the list.
    pub fn index_of(&self, id: FavoriteId) -> Option<usize> {
        self.entries.iter().position(|f| f.id == id)
    }

    /// Moves the favorite at `from` to position `to` (the entries between shift by one, drag and drop); false when
    /// either is out of range or they are the same.
    pub fn move_to(&mut self, from: usize, to: usize) -> bool {
        move_entry(&mut self.entries, from, to)
    }

    /// The item `from` was renamed or moved to `to`: the favorites at or below it (and the hidden ones) follow it.
    /// Returns whether any changed.
    pub fn follow_move(&mut self, from: &ItemPath, to: &ItemPath, case: PathCase) -> bool {
        let mut changed = false;
        for target in self.entries.iter_mut().map(|f| &mut f.target).chain(&mut self.hidden) {
            if let Some(new) = target.rebased(from, to, case) {
                *target = new;
                changed = true;
            }
        }
        changed
    }
}

/// A favorite [`FavoriteList::take`] removed, with what [`FavoriteList::restore`] needs to put it back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Removed {
    pub favorite: Favorite,
    pub index: usize,
    pub hidden: bool,
}

/// The paths of an exported list: one per line; blank lines and lines starting with `#` are skipped, surrounding
/// white space and quotes are removed.
pub fn parse_path_list(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let unquoted = line.strip_prefix('"').and_then(|l| l.strip_suffix('"')).unwrap_or(line);
            unquoted.trim().to_owned()
        })
        .filter(|path| !path.is_empty())
        .collect()
}

/// The text file of an exported list: one path per line.
pub fn format_path_list<'a>(paths: impl IntoIterator<Item = &'a str>) -> String {
    let mut text = String::new();
    for path in paths {
        text.push_str(path);
        text.push('\n');
    }
    text
}
