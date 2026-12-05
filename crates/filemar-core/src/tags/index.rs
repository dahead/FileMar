//! The tag index: which items carry tags, with their stored value. A cache in the config folder (`tags.json`,
//! saved as path → value) for the view of all items with a tag, since attributes cannot be searched; the files
//! stay the truth. It learns from what filemar writes and from every folder whose tags a list reads. Paths that
//! are not valid Unicode are not indexed.

use super::tag::{has, names};
use filemar_fs::path::{PathCase, PathKey};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// File name of the index in the config folder.
pub const INDEX_FILE: &str = "tags.json";

/// Tagged items by path key ([`PathCase::path_key`]): the item's path as given and its stored value. Set the path
/// case after loading.
#[derive(Clone, Debug, Default)]
pub struct TagIndex {
    items: BTreeMap<PathKey, (String, String)>,
    case: PathCase,
    /// Counts changes, so views and the saving know when to look again (not saved).
    version: u64,
}

impl TagIndex {
    pub fn new(case: PathCase) -> Self {
        Self { case, ..Self::default() }
    }

    /// Re-keys the items for `case` (after loading).
    pub fn set_case(&mut self, case: PathCase) {
        self.case = case;
        let old = std::mem::take(&mut self.items);
        self.items = old.into_values().map(|(path, value)| (case.path_key(Path::new(&path)), (path, value))).collect();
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
        self.items.get(&self.case.path_key(path)).map(|(_, v)| v.as_str())
    }

    /// Records `path`'s stored value (`None` or empty: no tags); returns whether the index changed.
    pub fn set(&mut self, path: &Path, value: Option<&str>) -> bool {
        let Some(text) = path.to_str() else { return false };
        let key = self.case.path_key(path);
        let changed = match value.filter(|v| names(v).next().is_some()) {
            Some(v) if self.items.get(&key).is_some_and(|(p, old)| old == v && p == text) => false,
            Some(v) => {
                self.items.insert(key, (text.to_owned(), v.to_owned()));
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
    pub fn move_path(&mut self, from: &Path, to: &Path) {
        let from_key = self.case.path_key(from);
        let mut keys: Vec<PathKey> = self.children_of(&from_key).collect();
        if self.items.contains_key(&from_key) {
            keys.push(from_key.clone());
        }
        let depth = from_key.as_path().components().count();
        for key in keys {
            let (path, value) = self.items.remove(&key).expect("key listed above");
            let rest: PathBuf = Path::new(&path).components().skip(depth).collect();
            let new = if rest.as_os_str().is_empty() { to.to_owned() } else { to.join(rest) };
            self.set(&new, Some(&value));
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
    pub fn paths_with(&self, name: &str) -> Vec<PathBuf> {
        self.items.values().filter(|(_, v)| has(v, name)).map(|(p, _)| PathBuf::from(p)).collect()
    }

    /// The items below `folder` (all depths) with their stored values.
    pub fn under(&self, folder: &Path) -> Vec<(PathBuf, String)> {
        let key = self.case.path_key(folder);
        let found: Vec<PathKey> = self.children_of(&key).collect();
        found.iter().filter_map(|k| self.items.get(k)).map(|(p, v)| (PathBuf::from(p), v.clone())).collect()
    }

    /// Every indexed item with its stored value.
    pub fn iter(&self) -> impl Iterator<Item = (&Path, &str)> {
        self.items.values().map(|(p, v)| (Path::new(p.as_str()), v.as_str()))
    }
}

impl Serialize for TagIndex {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_map(self.items.values().map(|(p, v)| (p, v)))
    }
}

impl<'de> Deserialize<'de> for TagIndex {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let saved = BTreeMap::<String, String>::deserialize(d)?;
        let case = PathCase::default();
        let items = saved.into_iter().map(|(p, v)| (case.path_key(Path::new(&p)), (p, v))).collect();
        Ok(Self { items, case, version: 0 })
    }
}
