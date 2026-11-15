//! Sorting on index vectors – items are never moved.
//!
//! Rules (as in FileMan / Explorer): folders always come before files, also when sorting descending;
//! within a group the key decides, ties are broken by the natural name order; descending reverses
//! key and tie-breaker. Folder sizes count once computed (the caller stores them in `FileItem::size`).

use super::Listing;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

/// Above this many items sorting runs in parallel.
const PARALLEL_THRESHOLD: usize = 20_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SortKey {
    #[default]
    Name,
    Modified,
    Type,
    Size,
    Created,
    Accessed,
    Changed,
    /// The marks of "Compare the two lists" (differences first); like `Name` while not comparing.
    Compare,
    /// The items' tags in tag list order (items without tags last), see [`tag_rank`].
    Tags,
}

impl SortKey {
    /// Direction used when the user switches to this key: newest and largest first.
    pub fn starts_descending(self) -> bool {
        !matches!(self, SortKey::Name | SortKey::Type | SortKey::Compare | SortKey::Tags)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SortOrder {
    pub key: SortKey,
    pub descending: bool,
}

impl SortOrder {
    /// The order after clicking the header of `key`: same key toggles, a new key starts in its default direction.
    pub fn clicked(self, key: SortKey) -> SortOrder {
        if key == self.key {
            SortOrder { key, descending: !self.descending }
        } else {
            SortOrder { key, descending: key.starts_descending() }
        }
    }
}

/// Natural, case-insensitive comparison of lowercase names ("file2" < "file10"), close to Explorer's
/// `StrCmpLogicalW`: digit runs compare by value, then by length (fewer leading zeros first).
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    // Equal prefixes compare equal, so skip them quickly; if the first difference is inside a digit run,
    // start at the beginning of that run so the numbers are compared as a whole.
    let mut start = common_prefix(a, b);
    while start > 0 && a[start - 1].is_ascii_digit() {
        start -= 1;
    }
    let (mut i, mut j) = (start, start);
    while i < a.len() && j < b.len() {
        let (ca, cb) = (a[i], b[j]);
        if ca.is_ascii_digit() && cb.is_ascii_digit() {
            let (si, sj) = (i, j);
            while i < a.len() && a[i] == b'0' {
                i += 1;
            }
            while j < b.len() && b[j] == b'0' {
                j += 1;
            }
            let (ni, nj) = (i, j);
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let ord =
                (i - ni).cmp(&(j - nj)).then_with(|| a[ni..i].cmp(&b[nj..j])).then_with(|| (i - si).cmp(&(j - sj)));
            if ord != Ordering::Equal {
                return ord;
            }
        } else {
            if ca != cb {
                return ca.cmp(&cb);
            }
            i += 1;
            j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}

/// Length of the common prefix of `a` and `b`, compared 8 bytes at a time.
fn common_prefix(a: &[u8], b: &[u8]) -> usize {
    let n = a.len().min(b.len());
    let mut i = 0;
    while i + 8 <= n {
        let x = u64::from_le_bytes(a[i..i + 8].try_into().expect("8 bytes"));
        let y = u64::from_le_bytes(b[i..i + 8].try_into().expect("8 bytes"));
        if x != y {
            return i + ((x ^ y).trailing_zeros() / 8) as usize;
        }
        i += 8;
    }
    while i < n && a[i] == b[i] {
        i += 1;
    }
    i
}

/// Returns the item indices of `l` in the given order.
pub fn sorted_indices(l: &Listing, order: SortOrder) -> Vec<u32> {
    let mut idx: Vec<u32> = (0..l.len() as u32).collect();
    sort_indices(l, &mut idx, order);
    idx
}

/// Sorts an existing index vector (e.g. a filtered subset) in place.
///
/// The sort runs on compact entries (primary key, 8-byte name key, index) so most comparisons touch only
/// these 32 bytes; equal name keys fall back to the full natural comparison.
pub fn sort_indices(l: &Listing, idx: &mut [u32], order: SortOrder) {
    sort_indices_ranked(l, idx, order, &[]);
}

/// [`sort_indices`] where [`SortKey::Compare`] and [`SortKey::Tags`] sort by `outer_ranks` (by item index, smaller
/// first; items without one last): the compare marks' ranks or [`tag_rank`]s.
pub fn sort_indices_ranked(l: &Listing, idx: &mut [u32], order: SortOrder, outer_ranks: &[u64]) {
    let ranks = if order.key == SortKey::Type { l.extensions().ranks() } else { Vec::new() };
    let mut entries: Vec<SortEntry> = idx
        .iter()
        .map(|&i| {
            let item = l.item(i as usize);
            let primary = match order.key {
                SortKey::Name => 0,
                // i64 -> order-preserving u64
                SortKey::Modified => (item.modified as u64) ^ (1 << 63),
                SortKey::Created => (item.created as u64) ^ (1 << 63),
                SortKey::Accessed => (l.accessed(i as usize) as u64) ^ (1 << 63),
                SortKey::Changed => (l.changed(i as usize) as u64) ^ (1 << 63),
                SortKey::Size => item.size,
                SortKey::Type => u64::from(ranks[item.ext_id as usize]),
                SortKey::Compare | SortKey::Tags => outer_ranks.get(i as usize).copied().unwrap_or(u64::MAX),
            };
            // Folders first in both directions: the group is not affected by `descending`.
            let group = if item.is_dir() { 0 } else { 1 };
            SortEntry { group, primary, name_key: item.name_key, index: i }
        })
        .collect();
    let cmp = |a: &SortEntry, b: &SortEntry| {
        a.group.cmp(&b.group).then_with(|| {
            let ord = a
                .primary
                .cmp(&b.primary)
                .then_with(|| a.name_key.cmp(&b.name_key))
                .then_with(|| natural_cmp(l.lower(a.index as usize), l.lower(b.index as usize)))
                .then_with(|| a.index.cmp(&b.index));
            if order.descending { ord.reverse() } else { ord }
        })
    };
    if entries.len() >= PARALLEL_THRESHOLD {
        entries.par_sort_unstable_by(cmp);
    } else {
        entries.sort_unstable_by(cmp);
    }
    for (slot, e) in idx.iter_mut().zip(&entries) {
        *slot = e.index;
    }
}

/// Sort rank of an item with the tags `mask` (bits by tag list position): items carrying the first tag of the list
/// come first, among them by the following tags; items without tags last.
pub fn tag_rank(mask: u64) -> u64 {
    if mask == 0 { u64::MAX } else { !mask.reverse_bits() }
}

struct SortEntry {
    group: u8,
    primary: u64,
    name_key: [u64; 2],
    index: u32,
}

/// 16-byte prefix key (two `u64`, compared in order) whose order agrees with [`natural_cmp`]: if two keys differ, they compare like the
/// names. Encoding of the lowercase name: plain bytes as they are; a digit run as `0x30`, number of
/// significant digits + 1, the significant digits, number of leading zeros + 1; zero padding at the end.
pub fn natural_key(lower: &str) -> [u64; 2] {
    const LEN: usize = 16;
    let s = lower.as_bytes();
    let mut out = [0u8; LEN];
    let mut n = 0;
    let mut push = |b: u8, n: &mut usize| {
        if *n < LEN {
            out[*n] = b;
            *n += 1;
        }
    };
    let mut i = 0;
    while i < s.len() && n < LEN {
        if !s[i].is_ascii_digit() {
            push(s[i], &mut n);
            i += 1;
            continue;
        }
        let start = i;
        while i < s.len() && s[i] == b'0' {
            i += 1;
        }
        let significant = i;
        while i < s.len() && s[i].is_ascii_digit() {
            i += 1;
        }
        push(b'0', &mut n);
        push((i - significant + 1).min(255) as u8, &mut n);
        for &d in &s[significant..i] {
            push(d, &mut n);
        }
        push((significant - start + 1).min(255) as u8, &mut n);
    }
    let (hi, lo) = out.split_at(8);
    [u64::from_be_bytes(hi.try_into().expect("8 bytes")), u64::from_be_bytes(lo.try_into().expect("8 bytes"))]
}

/// Position at which `item` belongs in the sorted `idx` (binary search), for incremental watcher inserts
/// without a full re-sort.
pub fn insert_position(l: &Listing, idx: &[u32], order: SortOrder, item: u32) -> usize {
    let cmp = Comparer::new(l, order);
    idx.partition_point(|&probe| cmp.cmp(probe, item) == Ordering::Less)
}

/// Merges the sorted items `add` into the sorted `idx` (watcher inserts: O(n + k) instead of a full sort).
pub fn merge_sorted(l: &Listing, idx: &mut Vec<u32>, add: &[u32], order: SortOrder) {
    if add.is_empty() {
        return;
    }
    let cmp = Comparer::new(l, order);
    let old = std::mem::take(idx);
    idx.reserve(old.len() + add.len());
    let (mut a, mut b) = (0, 0);
    while a < old.len() && b < add.len() {
        if cmp.cmp(add[b], old[a]) == Ordering::Less {
            idx.push(add[b]);
            b += 1;
        } else {
            idx.push(old[a]);
            a += 1;
        }
    }
    idx.extend_from_slice(&old[a..]);
    idx.extend_from_slice(&add[b..]);
}

/// Comparison of two items with the same rules as [`sort_indices`] (for single lookups).
struct Comparer<'a> {
    listing: &'a Listing,
    order: SortOrder,
    /// Extension ranks, only for sorting by type.
    ranks: Vec<u16>,
}

impl<'a> Comparer<'a> {
    fn new(listing: &'a Listing, order: SortOrder) -> Self {
        let ranks = if order.key == SortKey::Type { listing.extensions().ranks() } else { Vec::new() };
        Self { listing, order, ranks }
    }

    fn cmp(&self, x: u32, y: u32) -> Ordering {
        let (ex, ey) = (self.listing.item(x as usize), self.listing.item(y as usize));
        let by_kind = ey.is_dir().cmp(&ex.is_dir());
        if by_kind != Ordering::Equal {
            return by_kind;
        }
        let by_key = match self.order.key {
            SortKey::Name => Ordering::Equal,
            SortKey::Modified => ex.modified.cmp(&ey.modified),
            SortKey::Created => ex.created.cmp(&ey.created),
            SortKey::Accessed => self.listing.accessed(x as usize).cmp(&self.listing.accessed(y as usize)),
            SortKey::Changed => self.listing.changed(x as usize).cmp(&self.listing.changed(y as usize)),
            SortKey::Size => ex.size.cmp(&ey.size),
            SortKey::Type => self.ranks[ex.ext_id as usize].cmp(&self.ranks[ey.ext_id as usize]),
            // Items added while sorted by compare marks or tags go by name until the list is sorted again.
            SortKey::Compare | SortKey::Tags => Ordering::Equal,
        };
        let ord = by_key
            .then_with(|| natural_cmp(self.listing.lower(x as usize), self.listing.lower(y as usize)))
            .then_with(|| x.cmp(&y));
        if self.order.descending { ord.reverse() } else { ord }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listing::{ATTR_DIRECTORY, ItemMeta};

    #[test]
    fn natural_order() {
        let mut v = vec!["file10", "file2", "file1", "file02", "a", "file"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, ["a", "file", "file1", "file2", "file02", "file10"]);
    }

    #[test]
    fn natural_order_with_long_common_prefixes() {
        let mut v = vec![
            "report_12_0346.pdf",
            "report_12_0345.pdf",
            "report_9_0001.pdf",
            "report_12_345.pdf",
            "report_12_0345",
        ];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(
            v,
            ["report_9_0001.pdf", "report_12_345.pdf", "report_12_0345", "report_12_0345.pdf", "report_12_0346.pdf"]
        );
        assert_eq!(common_prefix(b"abcdefghij", b"abcdefghiX"), 9);
        assert_eq!(natural_cmp("x100", "x99"), Ordering::Greater);
        assert_eq!(natural_cmp("same", "same"), Ordering::Equal);
    }

    #[test]
    fn natural_key_agrees_with_natural_cmp() {
        let words = [
            "",
            "a",
            "a1",
            "a01",
            "a001",
            "a10",
            "a9",
            "a!",
            "a~",
            "ab",
            "a b",
            "file",
            "file1",
            "file02",
            "x0",
            "x00",
            "x0a",
            "1",
            "10",
            "9",
            "0",
            "z",
            "é1",
            "report_12_0345",
            "report_12_345",
            "abcdefgh",
            "abcdefghi",
        ];
        for a in words {
            for b in words {
                let (ka, kb) = (natural_key(a), natural_key(b));
                if ka != kb {
                    assert_eq!(ka.cmp(&kb), natural_cmp(a, b), "{a:?} vs {b:?}");
                }
            }
        }
    }

    fn sample() -> Listing {
        let mut l = Listing::default();
        let f = |size, modified| ItemMeta { size, modified, ..Default::default() };
        l.push_str("b10.txt", f(30, 3));
        l.push_str("Dir", ItemMeta { attrs: ATTR_DIRECTORY, ..Default::default() });
        l.push_str("b2.rs", f(10, 1));
        l.push_str("a.zip", f(20, 2));
        l
    }

    fn names(l: &Listing, idx: &[u32]) -> Vec<String> {
        idx.iter().map(|&i| l.name(i as usize).to_owned()).collect()
    }

    #[test]
    fn folders_first_in_both_directions() {
        let l = sample();
        let asc = sorted_indices(&l, SortOrder { key: SortKey::Name, descending: false });
        assert_eq!(names(&l, &asc), ["Dir", "a.zip", "b2.rs", "b10.txt"]);
        let desc = sorted_indices(&l, SortOrder { key: SortKey::Name, descending: true });
        assert_eq!(names(&l, &desc), ["Dir", "b10.txt", "b2.rs", "a.zip"]);
        let size = sorted_indices(&l, SortOrder { key: SortKey::Size, descending: true });
        assert_eq!(names(&l, &size), ["Dir", "b10.txt", "a.zip", "b2.rs"]);
        let ty = sorted_indices(&l, SortOrder { key: SortKey::Type, descending: false });
        assert_eq!(names(&l, &ty), ["Dir", "b2.rs", "b10.txt", "a.zip"]);
    }

    #[test]
    fn insert_position_matches_full_sort() {
        let mut l = sample();
        let order = SortOrder { key: SortKey::Modified, descending: false };
        let idx = sorted_indices(&l, order);
        l.push_str("new.txt", ItemMeta { modified: 2, ..Default::default() });
        let pos = insert_position(&l, &idx, order, 4);
        let mut expected = idx.clone();
        expected.insert(pos, 4);
        assert_eq!(expected, sorted_indices(&l, order));
    }

    /// Search hits arrive in batches: each batch is sorted alone and merged in. That must give the full sort for
    /// every key and direction, also when a later batch brings new extensions (the type ranks change).
    #[test]
    fn merging_sorted_batches_matches_full_sort() {
        let keys = [SortKey::Name, SortKey::Size, SortKey::Modified, SortKey::Type];
        for key in keys {
            for descending in [false, true] {
                let order = SortOrder { key, descending };
                let mut l = Listing::default();
                let mut idx: Vec<u32> = Vec::new();
                let batches: [&[(&str, u64, i64)]; 3] = [
                    &[("m.txt", 5, 9), ("b.rs", 7, 1), ("k10.txt", 1, 4)],
                    &[("a.zip", 3, 3), ("k2.txt", 9, 2)],
                    &[("c.md", 5, 5), ("Z.rs", 2, 7), ("a.txt", 4, 6), ("b.txt", 4, 6)],
                ];
                for batch in batches {
                    let start = l.len() as u32;
                    for &(name, size, modified) in batch {
                        l.push_str(name, ItemMeta { size, modified, ..Default::default() });
                    }
                    let mut new: Vec<u32> = (start..l.len() as u32).collect();
                    sort_indices(&l, &mut new, order);
                    merge_sorted(&l, &mut idx, &new, order);
                }
                assert_eq!(names(&l, &idx), names(&l, &sorted_indices(&l, order)), "{order:?}");
            }
        }
    }

    #[test]
    fn header_clicks() {
        let o = SortOrder::default().clicked(SortKey::Size);
        assert_eq!(o, SortOrder { key: SortKey::Size, descending: true });
        assert!(!o.clicked(SortKey::Size).descending);
        assert_eq!(o.clicked(SortKey::Name), SortOrder { key: SortKey::Name, descending: false });
    }
}
