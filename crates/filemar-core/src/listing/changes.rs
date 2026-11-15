//! Applying watcher changes to a shown listing without reading the folder again: changed entries are updated in
//! place, new ones appended to the arena, deleted ones marked removed; the sorted order is fixed with one pass
//! (remove) and one merge (insert) – O(n + k log k) for k changes in a folder of n items, no full re-sort.

use super::sort::{self, SortOrder};
use super::{ATTR_DIRECTORY, ItemMeta, Listing};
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
    pub added: Vec<u32>,
    pub removed: Vec<u32>,
    pub updated: Vec<u32>,
}

/// Name → item index of a listing, built on the first change and kept up to date by [`apply`].
#[derive(Default)]
pub struct NameIndex {
    /// Keys are already hashes ([`name_hash`]); a collision falls back to a linear search.
    map: HashMap<u64, u32, BuildHasherDefault<PassThrough>>,
    built_for: usize,
}

impl NameIndex {
    fn build(&mut self, l: &Listing) {
        self.map.clear();
        self.map.reserve(l.len());
        for i in 0..l.len() {
            if !l.item(i).is_removed() {
                self.map.entry(name_hash(l.os_name(i))).or_insert(i as u32);
            }
        }
        self.built_for = l.len();
    }

    /// The live item named `name` (builds the index on first use).
    pub fn lookup(&mut self, l: &Listing, name: &OsStr) -> Option<usize> {
        if self.built_for != l.len() {
            self.build(l);
        }
        self.find(l, name)
    }

    fn find(&self, l: &Listing, name: &OsStr) -> Option<usize> {
        let hit = self.map.get(&name_hash(name)).map(|&i| i as usize);
        match hit {
            Some(i) if l.os_name(i) == name && !l.item(i).is_removed() => Some(i),
            // Hash collision (or a stale entry): look it up the slow way.
            Some(_) => (0..l.len()).find(|&i| l.os_name(i) == name && !l.item(i).is_removed()),
            None => None,
        }
    }
}

/// Applies `changes` to `l` and its sorted index vector `order` (sorted by `sort`). `index` must belong to `l`:
/// reset it (`NameIndex::default()`) whenever the listing is replaced.
pub fn apply(
    l: &mut Listing,
    order: &mut Vec<u32>,
    sort: SortOrder,
    index: &mut NameIndex,
    changes: &[Change],
) -> Applied {
    if index.built_for == 0 || index.built_for > l.len() {
        index.build(l);
    }
    let mut applied = Applied::default();
    for change in changes {
        match (index.find(l, &change.name), change.meta) {
            (Some(i), Some(mut meta)) => {
                // A folder's entry has no size of its own (0, or a block size): one in the listing was calculated
                // ("Calculate folder sizes") and stays when the entry changes (its time, after a write inside).
                let old = l.meta(i);
                if old.attrs & ATTR_DIRECTORY != 0 && meta.attrs & ATTR_DIRECTORY != 0 {
                    meta.size = old.size;
                }
                l.set_meta(i, meta);
                applied.updated.push(i as u32);
            }
            (Some(i), None) => {
                l.mark_removed(i);
                index.map.remove(&name_hash(&change.name));
                applied.removed.push(i as u32);
            }
            (None, Some(meta)) => {
                l.push_os(&change.name, meta);
                let i = l.len() - 1;
                index.map.insert(name_hash(&change.name), i as u32);
                applied.added.push(i as u32);
            }
            (None, None) => {}
        }
    }
    index.built_for = l.len();
    // Updated items may move (size, date, folder ↔ file): take them out and merge them back in.
    let mut out: Vec<u32> = applied.removed.iter().chain(&applied.updated).copied().collect();
    if !out.is_empty() {
        out.sort_unstable();
        order.retain(|i| out.binary_search(i).is_err());
    }
    let mut add: Vec<u32> = applied.added.iter().chain(&applied.updated).copied().collect();
    sort::sort_indices(l, &mut add, sort);
    sort::merge_sorted(l, order, &add, sort);
    applied
}

/// FxHash-style hash of a file name: fast, and good enough with the collision fallback.
fn name_hash(name: &OsStr) -> u64 {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(size: u64, modified: i64) -> ItemMeta {
        ItemMeta { attrs: ATTR_DIRECTORY, size, modified, ..Default::default() }
    }

    #[test]
    fn a_changed_folder_keeps_its_calculated_size() {
        let mut l = Listing::default();
        l.push_os(OsStr::new("photos"), folder(0, 1));
        // "Calculate folder sizes" stored the total.
        l.set_meta(0, folder(5_000_000, 1));
        let (mut order, mut index) = (vec![0], NameIndex::default());
        let change = Change { name: "photos".into(), meta: Some(folder(0, 2)) };
        apply(&mut l, &mut order, SortOrder::default(), &mut index, &[change]);
        assert_eq!(l.meta(0).size, 5_000_000);
        assert_eq!(l.meta(0).modified, 2);
    }

    #[test]
    fn a_file_takes_its_new_size() {
        let mut l = Listing::default();
        l.push_os(OsStr::new("a.txt"), ItemMeta { size: 10, ..Default::default() });
        let (mut order, mut index) = (vec![0], NameIndex::default());
        let change = Change { name: "a.txt".into(), meta: Some(ItemMeta { size: 0, ..Default::default() }) };
        apply(&mut l, &mut order, SortOrder::default(), &mut index, &[change]);
        assert_eq!(l.meta(0).size, 0);
    }
}
