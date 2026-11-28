//! The shelf: files and folders collected from any number of folders, then copied or moved together in one
//! operation. One shelf per process, saved with the session (paths only, nothing is read ahead). A path is on the
//! shelf at most once, and nothing lies below a folder that is already on it (copying both would copy the inner
//! item twice); adding a folder takes the items below it off.

use filemar_fs::paths::PathCase;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// One collected file or folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShelfItem {
    pub path: PathBuf,
    pub dir: bool,
}

impl ShelfItem {
    /// The folder the item lies in (empty for a root).
    pub fn folder(&self) -> &Path {
        self.path.parent().unwrap_or(Path::new(""))
    }

    /// The item's name (the whole path for a root such as `C:\` or `/`).
    pub fn name(&self) -> String {
        self.path.file_name().map_or_else(|| self.path.to_string_lossy(), |n| n.to_string_lossy()).into_owned()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Saved", into = "Saved")]
pub struct Shelf {
    /// In the order they were added.
    items: Vec<ShelfItem>,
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
    pub fn items(&self) -> &[ShelfItem] {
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

    /// Adds `items` (path, is folder) at the end. Items already on the shelf or below a folder on it are left out;
    /// a new folder takes the items below it off.
    pub fn add(&mut self, items: impl IntoIterator<Item = (PathBuf, bool)>, case: PathCase) -> Added {
        let mut added = Added::default();
        for (path, dir) in items {
            if path.as_os_str().is_empty() {
                continue;
            }
            if self
                .items
                .iter()
                .any(|i| case.is_under(&path, &i.path) && (i.dir || case.path_key(&i.path) == case.path_key(&path)))
            {
                added.present += 1;
                continue;
            }
            if dir {
                self.items.retain(|i| !case.is_under(&i.path, &path));
            }
            self.items.push(ShelfItem { path, dir });
            added.added += 1;
        }
        added
    }

    /// Takes `paths` off the shelf; returns how many were on it.
    pub fn remove(&mut self, paths: &[PathBuf], case: PathCase) -> usize {
        let keys: Vec<String> = paths.iter().map(|p| case.path_key(p)).collect();
        let before = self.items.len();
        self.items.retain(|i| !keys.contains(&case.path_key(&i.path)));
        before - self.items.len()
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// The items by folder: the folders in the order their first item was added.
    pub fn groups(&self, case: PathCase) -> Vec<Group> {
        let mut groups: Vec<(String, Group)> = Vec::new();
        for (index, item) in self.items.iter().enumerate() {
            let key = case.path_key(item.folder());
            match groups.iter_mut().find(|(k, _)| *k == key) {
                Some((_, group)) => group.items.push(index),
                None => groups.push((key, Group { folder: item.folder().to_path_buf(), items: vec![index] })),
            }
        }
        groups.into_iter().map(|(_, g)| g).collect()
    }

    /// What a copy or move into `target` does with the items for which `usable` holds (the others, such as items
    /// that no longer exist, are not part of it).
    pub fn plan(&self, target: &Path, case: PathCase, usable: impl Fn(&ShelfItem) -> bool) -> Plan {
        let mut plan = Plan::default();
        let target_key = case.path_key(target);
        for item in self.items.iter().filter(|i| usable(i)) {
            if case.path_key(item.folder()) == target_key {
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

/// The form in `session.json`: paths as text. A path that is no valid Unicode (possible on Linux) is not saved.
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
        let items = saved.items.into_iter().map(|i| ShelfItem { path: PathBuf::from(i.path), dir: i.dir }).collect();
        Shelf { items }
    }
}

impl From<Shelf> for Saved {
    fn from(shelf: Shelf) -> Self {
        let items = shelf
            .items
            .into_iter()
            .filter_map(|i| Some(SavedItem { path: i.path.into_os_string().into_string().ok()?, dir: i.dir }))
            .collect();
        Saved { items }
    }
}
