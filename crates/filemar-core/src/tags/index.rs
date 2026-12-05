//! The tag index: which items carry tags, with their stored value. A cache in the config folder (`tags.json`,
//! saved as path → value) for the view of all items with a tag, since attributes cannot be searched; the files
//! stay the truth. It learns from what filemar writes and from every folder whose tags a list reads. Paths that
//! are not valid Unicode are not indexed.

use super::tag::{has, names};
use filemar_fs::path::{LocalPath, PathCase, PathKey};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;
use std::path::Path;

/// File name of the index in the config folder.
pub const INDEX_FILE: &str = "tags.json";

/// Tagged items by path key ([`PathCase::path_key`]). Set the path case after loading.
#[derive(Clone, Debug, Default)]
pub struct TagIndex {
    items: BTreeMap<PathKey, Tagged>,
    case: PathCase,
    /// Counts changes, so views and the saving know when to look again (not saved).
    version: u64,
}

/// An indexed item: its path as given (valid Unicode) and its stored value.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Tagged {
    path: LocalPath,
    value: String,
}

impl TagIndex {
    pub fn new(case: PathCase) -> Self {
        Self { case, ..Self::default() }
    }

    /// Re-keys the items for `case` (after loading).
    pub fn set_case(&mut self, case: PathCase) {
        self.case = case;
        let old = std::mem::take(&mut self.items);
        self.items = old.into_values().map(|item| (case.path_key(&item.path), item)).collect();
        self.version += 1;
    }

    /// Changes with every change of the index.
    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The stored value of `path`, as far as the index knows.
    pub fn get(&self, path: &Path) -> Option<&str> {
        self.items.get(&self.case.path_key(path)).map(|item| item.value.as_str())
    }

    /// Records `path`'s stored value (`None` or empty: no tags); returns whether the index changed.
    pub fn set(&mut self, path: &Path, value: Option<&str>) -> bool {
        if path.to_str().is_none() {
            return false;
        }
        let key = self.case.path_key(path);
        let changed = match value.filter(|v| names(v).next().is_some()) {
            Some(v) if self.items.get(&key).is_some_and(|old| old.value == v && old.path.as_path() == path) => false,
            Some(v) => {
                self.items.insert(key, Tagged { path: LocalPath::from_system(path), value: v.to_owned() });
                true
            }
            None => self.items.remove(&key).is_some(),
        };
        self.version += u64::from(changed);
        changed
    }

    /// Records the tags read for all items of `folder`: `tagged` holds the items carrying tags (name, value);
    /// indexed items directly in `folder` that are not among them lost their tags. Returns whether it changed.
    pub fn sync_folder<'a>(&mut self, folder: &Path, tagged: impl IntoIterator<Item = (&'a str, &'a str)>) -> bool {
        let mut seen = Vec::new();
        let mut changed = false;
        for (name, value) in tagged {
            let path = folder.join(name);
            changed |= self.set(&path, Some(value));
            seen.push(self.case.path_key(&path));
        }
        let folder_key = self.case.path_key(folder);
        let gone: Vec<PathKey> = self
            .children_of(&folder_key)
            .filter(|k| !seen.contains(k) && k.as_path().parent() == Some(folder_key.as_path()))
            .collect();
        changed |= !gone.is_empty();
        for key in gone {
            self.items.remove(&key);
        }
        self.version += u64::from(changed);
        changed
    }

    /// Keys of the items below the folder with key `folder_key` (all depths).
    fn children_of<'a>(&'a self, folder_key: &'a PathKey) -> impl Iterator<Item = PathKey> + 'a {
        self.items
            .range::<PathKey, _>((std::ops::Bound::Excluded(folder_key), std::ops::Bound::Unbounded))
            .take_while(move |(k, _)| k.as_str().starts_with(folder_key.as_str()))
            .filter(move |(k, _)| self.case.is_under(k.as_path(), folder_key.as_path()))
            .map(|(k, _)| k.clone())
    }

    /// `from` (an item, or a folder with everything below it) was moved or renamed to `to`.
    pub fn move_path(&mut self, from: &LocalPath, to: &LocalPath) {
        let from_key = self.case.path_key(from);
        let mut keys: Vec<PathKey> = self.children_of(&from_key).collect();
        if self.items.contains_key(&from_key) {
            keys.push(from_key.clone());
        }
        for key in keys {
            let item = self.items.remove(&key).expect("key listed above");
            if let Some(new) = item.path.rebased(from, to, self.case) {
                self.set(&new, Some(&item.value));
            }
        }
        self.version += 1;
    }

    /// `path` (and everything below it) is gone.
    pub fn remove(&mut self, path: &Path) {
        let key = self.case.path_key(path);
        let keys: Vec<PathKey> = self.children_of(&key).chain(std::iter::once(key.clone())).collect();
        for key in keys {
            self.items.remove(&key);
        }
        self.version += 1;
    }

    /// The items carrying the tag `name`, in path order.
    pub fn paths_with(&self, name: &str) -> Vec<LocalPath> {
        self.items.values().filter(|item| has(&item.value, name)).map(|item| item.path.clone()).collect()
    }

    /// The items below `folder` (all depths) with their stored values.
    pub fn under(&self, folder: &Path) -> Vec<(LocalPath, String)> {
        let key = self.case.path_key(folder);
        let found: Vec<PathKey> = self.children_of(&key).collect();
        found.iter().filter_map(|k| self.items.get(k)).map(|item| (item.path.clone(), item.value.clone())).collect()
    }

    /// Every indexed item with its stored value.
    pub fn iter(&self) -> impl Iterator<Item = (&LocalPath, &str)> {
        self.items.values().map(|item| (&item.path, item.value.as_str()))
    }
}

impl Serialize for TagIndex {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_map(self.items.values().map(|item| (&item.path, &item.value)))
    }
}

impl<'de> Deserialize<'de> for TagIndex {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let saved = BTreeMap::<String, String>::deserialize(d)?;
        let case = PathCase::default();
        let items = saved
            .into_iter()
            .map(|(path, value)| (case.path_key(Path::new(&path)), Tagged { path: LocalPath::stored(path), value }))
            .collect();
        Ok(Self { items, case, version: 0 })
    }
}
