//! Applying watcher changes to a shown listing without reading the folder again: changed entries are updated in
//! place, new ones appended to the arena, deleted ones marked removed; the sorted order is fixed with one pass
//! (remove) and one merge (insert) – O(n + k log k) for k changes in a folder of n items, no full re-sort.

use super::sort::{self, FolderPlacement, SortDirection};
use super::{ItemIx, ItemMeta, ItemVec, Listing};
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::hash::{BuildHasherDefault, Hasher};

/// One changed entry: its metadata now, or `None` if it no longer exists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub name: OsString,
    pub meta: Option<ItemMeta>,
}

/// What [`apply`] did, in item indices.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Applied {
    pub added: Vec<ItemIx>,
    pub removed: Vec<ItemIx>,
    pub updated: Vec<ItemIx>,
}

impl Applied {
    /// Nothing was added, removed or updated.
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.updated.is_empty()
    }
}

/// Name → item index of a listing, built on the first change and kept up to date by [`apply`].
#[derive(Default)]
pub struct NameIndex {
    /// Keys are already hashes ([`name_hash`]); a collision falls back to a linear search.
    map: HashMap<u64, ItemIx, BuildHasherDefault<PassThrough>>,
    /// The length of the listing the index was built for or last kept up to date with; `None` before the first
    /// build.
    built_for: Option<usize>,
}

impl NameIndex {
    fn build(&mut self, l: &Listing) {
        self.map.clear();
        self.map.reserve(l.len());
        for i in l.ixs() {
            if !l[i].is_removed() {
                self.map.entry(name_hash(l.os_name(i))).or_insert(i);
            }
        }
        self.built_for = Some(l.len());
    }

    /// The live item named `name` (builds the index on first use).
    pub fn lookup(&mut self, l: &Listing, name: &OsStr) -> Option<ItemIx> {
        if self.built_for != Some(l.len()) {
            self.build(l);
        }
        self.find(l, name)
    }

    /// The live item whose name hashes to `hash` ([`name_hash`]; builds the index on first use). A name that
    /// shares its hash with another one may not be found.
    pub fn lookup_hash(&mut self, l: &Listing, hash: u64) -> Option<ItemIx> {
        if self.built_for != Some(l.len()) {
            self.build(l);
        }
        let i = self.map.get(&hash).copied()?;
        (l.contains(i) && !l[i].is_removed() && name_hash(l.os_name(i)) == hash).then_some(i)
    }

    fn find(&self, l: &Listing, name: &OsStr) -> Option<ItemIx> {
        let hit = self.map.get(&name_hash(name)).copied();
        match hit {
            Some(i) if l.os_name(i) == name && !l[i].is_removed() => Some(i),
            // Hash collision (or a stale entry): look it up the slow way.
            Some(_) => l.ixs().find(|&i| l.os_name(i) == name && !l[i].is_removed()),
            None => None,
        }
    }
}

/// Applies `changes` to `l` and its sorted index vector `order` (sorted by the ranks `ranks` gives for the changed
/// listing, in `direction`, the folders placed by `folders`). `index` must belong to `l`: reset it
/// (`NameIndex::default()`) whenever the listing is replaced.
pub fn apply(
    l: &mut Listing,
    order: &mut Vec<ItemIx>,
    ranks: &dyn Fn(&Listing) -> ItemVec<u64>,
    direction: SortDirection,
    folders: FolderPlacement,
    index: &mut NameIndex,
    changes: &[Change],
) -> Applied {
    if index.built_for.is_none_or(|n| n > l.len()) {
        index.build(l);
    }
    let mut applied = Applied::default();
    for change in changes {
        match (index.find(l, &change.name), change.meta) {
            (Some(i), Some(mut meta)) => {
                // A folder's entry has no size of its own (0, or a block size): one in the listing was calculated
                // ("Calculate folder sizes") and stays when the entry changes (its time, after a write inside).
                let old = l.meta(i);
                if old.kind.is_folder() && meta.kind.is_folder() {
                    meta.size = old.size;
                }
                l.set_meta(i, meta);
                applied.updated.push(i);
            }
            (Some(i), None) => {
                l.mark_removed(i);
                index.map.remove(&name_hash(&change.name));
                applied.removed.push(i);
                // The name is gone, and with it every further entry the folder listed for it.
                while l.has_fs_errors()
                    && let Some(repeat) = l.ixs().find(|&r| !l[r].is_removed() && l.os_name(r) == change.name)
                {
                    l.mark_removed(repeat);
                    applied.removed.push(repeat);
                }
            }
            (None, Some(meta)) => {
                let i = l.push_os(&change.name, meta);
                index.map.insert(name_hash(&change.name), i);
                applied.added.push(i);
            }
            (None, None) => {}
        }
    }
    index.built_for = Some(l.len());
    // Updated items may move (size, date, folder ↔ file): take them out and merge them back in.
    let mut out: Vec<ItemIx> = applied.removed.iter().chain(&applied.updated).copied().collect();
    if !out.is_empty() {
        out.sort_unstable();
        order.retain(|i| out.binary_search(i).is_err());
    }
    let mut add: Vec<ItemIx> = applied.added.iter().chain(&applied.updated).copied().collect();
    let ranks = ranks(l);
    sort::sort_indices(l, &mut add, &ranks, direction, folders);
    sort::merge_sorted(l, order, &add, &ranks, direction, folders);
    applied
}

/// FxHash-style hash of a file name: fast, and good enough with the collision fallback.
pub fn name_hash(name: &OsStr) -> u64 {
    let mut h: u64 = 0;
    let bytes = name.as_encoded_bytes();
    let (chunks, rest) = bytes.as_chunks::<8>();
    for c in chunks {
        h = (h.rotate_left(5) ^ u64::from_le_bytes(*c)).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
    for &b in rest {
        h = (h.rotate_left(5) ^ u64::from(b)).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
    h ^ bytes.len() as u64
}

/// Hasher for keys that already are hashes.
#[derive(Default)]
struct PassThrough(u64);

impl Hasher for PassThrough {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 << 8) | u64::from(b);
        }
    }

    fn write_u64(&mut self, n: u64) {
        self.0 = n;
    }
}
