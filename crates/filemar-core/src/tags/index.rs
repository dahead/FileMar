//! The tag index: which items carry tags, with their tags. A cache in the config folder (`tags.json`, saved as
//! path → stored value) for the view of all items with a tag, since attributes cannot be searched; the files stay
//! the truth. It learns from what filemar writes and from every folder whose tags a list reads. Paths that are not
//! valid Unicode are not indexed. Several filemar processes share the file: each joins in what the others wrote
//! ([`TagIndex::join`]).

use super::item::ItemTags;
use filemar_fs::path::{FileName, ItemPath, LocalPath, PathCase, PathKey};
use filemar_fs::tags::TagId;
use filemar_fs::transfer::Move;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::{BTreeMap, BTreeSet};

/// Tagged items by path key ([`PathCase::path_key`]). Set the path case after loading.
#[derive(Clone, Debug, Default)]
pub struct TagIndex {
    items: BTreeMap<PathKey, Tagged>,
    case: PathCase,
    /// Counts changes, so views and the saving know when to look again (not saved).
    version: u64,
}

/// An indexed item: its path as given (valid Unicode) and its tags (never empty).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Tagged {
    path: LocalPath,
    tags: ItemTags,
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

    /// Forgets every item; the index learns them again from the folders that are read.
    pub fn clear(&mut self) {
        self.items.clear();
        self.version += 1;
    }

    /// Records `path`'s tags (empty: none); returns whether the index changed.
    pub fn set(&mut self, path: &LocalPath, tags: &ItemTags) -> bool {
        if path.to_str().is_none() {
            return false;
        }
        let key = self.case.path_key(path);
        let changed = if tags.is_empty() {
            self.items.remove(&key).is_some()
        } else if self.items.get(&key).is_some_and(|old| old.tags == *tags && old.path == *path) {
            false
        } else {
            self.items.insert(key, Tagged { path: path.clone(), tags: tags.clone() });
            true
        };
        self.version += u64::from(changed);
        changed
    }

    /// Records the tags read for all items of `folder`: `tagged` holds the items carrying tags; indexed items
    /// directly in `folder` that are not among them lost their tags. Returns whether it changed.
    pub fn sync_folder<'a>(
        &mut self,
        folder: &LocalPath,
        tagged: impl IntoIterator<Item = (&'a FileName, &'a ItemTags)>,
    ) -> bool {
        let mut seen = Vec::new();
        let mut changed = false;
        for (name, tags) in tagged {
            let path = folder.join(name.as_str());
            changed |= self.set(&path, tags);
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

    /// Takes in what another process wrote to the index file: `base` is the file as this process last read or wrote
    /// it, `theirs` as it is now, both keyed for this index's path case. An item this process changed since `base`
    /// (tagged, retagged, untagged, moved) stays as it is here, every other one follows `theirs`. Returns whether the
    /// index changed.
    pub fn join(&mut self, base: &TagIndex, theirs: &TagIndex) -> bool {
        let keys: BTreeSet<&PathKey> = base.items.keys().chain(theirs.items.keys()).collect();
        let mut changed = false;
        for key in keys {
            let mine = self.items.get(key);
            if mine != base.items.get(key) {
                continue;
            }
            match theirs.items.get(key) {
                Some(item) if mine != Some(item) => {
                    self.items.insert(key.clone(), item.clone());
                    changed = true;
                }
                Some(_) => {}
                None => changed |= self.items.remove(key).is_some(),
            }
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

    /// Items (folders with everything below them) were renamed or moved by `moves`, those of one folder at once
    /// ([`Move::follow`]).
    pub fn follow(&mut self, moves: &[Move<ItemPath>]) {
        let mut keys: BTreeSet<PathKey> = BTreeSet::new();
        for step in moves {
            let from = self.case.path_key(&step.from.to_path_buf());
            keys.extend(self.children_of(&from));
            keys.insert(from);
        }
        // All leave their old paths before the first takes its new one, which may be another's old one.
        let taken: Vec<Tagged> = keys.iter().filter_map(|key| self.items.remove(key)).collect();
        for item in taken {
            if let Some(new) = Move::follow(moves, &item.path, self.case) {
                self.set(&new, &item.tags);
            }
        }
        self.version += 1;
    }

    /// `path` (and everything below it) is gone.
    pub fn remove(&mut self, path: &LocalPath) {
        let key = self.case.path_key(path);
        let keys: Vec<PathKey> = self.children_of(&key).chain(std::iter::once(key.clone())).collect();
        for key in keys {
            self.items.remove(&key);
        }
        self.version += 1;
    }

    /// The items carrying `tag`, in path order.
    pub fn paths_with(&self, tag: &TagId) -> Vec<LocalPath> {
        self.items.values().filter(|item| item.tags.contains(tag)).map(|item| item.path.clone()).collect()
    }

    /// The items below `folder` (all depths) with their tags.
    pub fn under(&self, folder: &LocalPath) -> Vec<(LocalPath, ItemTags)> {
        let key = self.case.path_key(folder);
        let found: Vec<PathKey> = self.children_of(&key).collect();
        found.iter().filter_map(|k| self.items.get(k)).map(|item| (item.path.clone(), item.tags.clone())).collect()
    }
}

impl Serialize for TagIndex {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_map(self.items.values().filter_map(|item| Some((&item.path, item.tags.stored()?))))
    }
}

impl<'de> Deserialize<'de> for TagIndex {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let saved = BTreeMap::<String, String>::deserialize(d)?;
        let case = PathCase::default();
        let items = saved
            .into_iter()
            .map(|(path, value)| (LocalPath::stored(path), ItemTags::parse(&value)))
            .filter(|(_, tags)| !tags.is_empty())
            .map(|(path, tags)| (case.path_key(&path), Tagged { path, tags }))
            .collect();
        Ok(Self { items, case, version: 0 })
    }
}
