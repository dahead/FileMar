//! The shelf: files and folders collected from any number of folders, then copied or moved together in one
//! operation. One shelf per process, saved with the session (paths only, nothing is read ahead). A path is on the
//! shelf at most once, and nothing lies below a folder that is already on it (copying both would copy the inner
//! item twice); adding a folder takes the items below it off.

use filemar_fs::listing::ItemKind;
use filemar_fs::path::{Item, PathCase, PathKey};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The folder a shelf item lies in (empty for a root).
pub fn folder_of(item: &Item) -> &Path {
    item.path.parent().unwrap_or(Path::new(""))
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Saved", into = "Saved")]
pub struct Shelf {
    /// In the order they were added.
    items: Vec<Item>,
}

/// What [`Shelf::add`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Added {
    /// New on the shelf.
    pub added: usize,
    /// Already on it, or below a folder on it.
    pub present: usize,
}

/// The items of one folder, as the shelf shows them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub folder: PathBuf,
    /// Indexes into [`Shelf::items`], in the order they were added.
    pub items: Vec<usize>,
}

/// What a copy or move of the shelf into one folder takes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// The items to copy or move.
    pub sources: Vec<PathBuf>,
    /// Items that already lie in the target folder (nothing to do).
    pub already_there: usize,
    /// Folders the target lies in (a folder cannot go into itself); they stay on the shelf.
    pub refused: Vec<PathBuf>,
}

impl Shelf {
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Whether `path` is on the shelf (itself, not below a folder on it).
    pub fn contains(&self, path: &Path, case: PathCase) -> bool {
        let key = case.path_key(path);
        self.items.iter().any(|i| case.path_key(&i.path) == key)
    }

    /// Adds `items` at the end. Items already on the shelf or below a folder on it are left out; a new folder takes
    /// the items below it off.
    pub fn add(&mut self, items: impl IntoIterator<Item = Item>, case: PathCase) -> Added {
        let mut added = Added::default();
        for item in items {
            let path = &item.path;
            if path.as_os_str().is_empty() {
                continue;
            }
            if self.items.iter().any(|i| {
                case.is_under(path, &i.path) && (i.is_folder() || case.path_key(&i.path) == case.path_key(path))
            }) {
                added.present += 1;
                continue;
            }
            if item.is_folder() {
                self.items.retain(|i| !case.is_under(&i.path, path));
            }
            self.items.push(item);
            added.added += 1;
        }
        added
    }

    /// Takes `paths` off the shelf; returns how many were on it.
    pub fn remove(&mut self, paths: &[PathBuf], case: PathCase) -> usize {
        let keys: Vec<PathKey> = paths.iter().map(|p| case.path_key(p)).collect();
        let before = self.items.len();
        self.items.retain(|i| !keys.contains(&case.path_key(&i.path)));
        before - self.items.len()
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// The items by folder: the folders in the order their first item was added.
    pub fn groups(&self, case: PathCase) -> Vec<Group> {
        let mut groups: Vec<(PathKey, Group)> = Vec::new();
        for (index, item) in self.items.iter().enumerate() {
            let key = case.path_key(folder_of(item));
            match groups.iter_mut().find(|(k, _)| *k == key) {
                Some((_, group)) => group.items.push(index),
                None => groups.push((key, Group { folder: folder_of(item).to_path_buf(), items: vec![index] })),
            }
        }
        groups.into_iter().map(|(_, g)| g).collect()
    }

    /// What a copy or move into `target` does with the items for which `usable` holds (the others, such as items
    /// that no longer exist, are not part of it).
    pub fn plan(&self, target: &Path, case: PathCase, usable: impl Fn(&Item) -> bool) -> Plan {
        let mut plan = Plan::default();
        let target_key = case.path_key(target);
        for item in self.items.iter().filter(|i| usable(i)) {
            if case.path_key(folder_of(item)) == target_key {
                plan.already_there += 1;
            } else if case.is_under(target, &item.path) {
                plan.refused.push(item.path.clone());
            } else {
                plan.sources.push(item.path.clone());
            }
        }
        plan
    }
}

/// The form in `session.json`: paths as text and whether each is a folder. A path that is no valid Unicode
/// (possible on Linux) is not saved.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    items: Vec<SavedItem>,
}

#[derive(Serialize, Deserialize)]
struct SavedItem {
    path: String,
    #[serde(default)]
    dir: bool,
}

impl From<Saved> for Shelf {
    fn from(saved: Saved) -> Self {
        let kind = |dir| if dir { ItemKind::Folder } else { ItemKind::File };
        let items = saved.items.into_iter().map(|i| Item::new(PathBuf::from(i.path), kind(i.dir))).collect();
        Shelf { items }
    }
}

impl From<Shelf> for Saved {
    fn from(shelf: Shelf) -> Self {
        let items = shelf
            .items
            .into_iter()
            .filter_map(|i| {
                let dir = i.is_folder();
                Some(SavedItem { path: i.path.into_os_string().into_string().ok()?, dir })
            })
            .collect();
        Saved { items }
    }
}
