//! Sorting on index vectors – items are never moved.
//!
//! Rules (as in Explorer): folders come before files (or after them, [`FolderPlacement::Last`]), also when sorting
//! descending; within a group the key decides, ties are broken by the natural name order; descending reverses
//! key and tie-breaker. Folder sizes count once computed (the caller stores them in `FileItem::size`).

use super::{ExtTable, ItemIx, ItemKind, ItemVec, Listing};
use crate::time::Timestamp;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

pub use super::natural::natural_cmp;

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
    pub fn start_direction(self) -> SortDirection {
        match self {
            SortKey::Name | SortKey::Type | SortKey::Compare | SortKey::Tags => SortDirection::Ascending,
            SortKey::Modified | SortKey::Size | SortKey::Created | SortKey::Accessed | SortKey::Changed => {
                SortDirection::Descending
            }
        }
    }
}

/// Which way a list is sorted: smallest, oldest or first in name order first, or the other way round.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SortDirection {
    #[default]
    Ascending,
    Descending,
}

impl SortDirection {
    /// The other direction.
    pub fn reversed(self) -> SortDirection {
        match self {
            SortDirection::Ascending => SortDirection::Descending,
            SortDirection::Descending => SortDirection::Ascending,
        }
    }

    /// `ord`, an ascending comparison, turned to run this way.
    pub fn apply(self, ord: Ordering) -> Ordering {
        match self {
            SortDirection::Ascending => ord,
            SortDirection::Descending => ord.reverse(),
        }
    }
}

/// Where the folders of a list go, in every view and both sort directions (a setting of all lists).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FolderPlacement {
    /// Folders before the files, as in Explorer.
    #[default]
    First,
    /// Files before the folders.
    Last,
}

impl FolderPlacement {
    /// Sort group of an item of kind `kind` (smaller first): folders (and links to them) and files apart, not
    /// affected by the sort direction.
    fn group(self, kind: ItemKind) -> u8 {
        let folder_rank = match self {
            FolderPlacement::First => 0,
            FolderPlacement::Last => 1,
        };
        if kind.is_folder() { folder_rank } else { 1 - folder_rank }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SortOrder {
    pub key: SortKey,
    /// Stored as the bool `descending`.
    #[serde(rename = "descending", with = "descending_flag")]
    pub direction: SortDirection,
}

/// [`SortDirection`] in its stored form, the bool `descending`.
mod descending_flag {
    use super::SortDirection;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(direction: &SortDirection, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bool(*direction == SortDirection::Descending)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<SortDirection, D::Error> {
        Ok(if bool::deserialize(d)? { SortDirection::Descending } else { SortDirection::Ascending })
    }
}

impl SortOrder {
    /// The order after clicking the header of `key`: same key toggles, a new key starts in its default direction.
    pub fn clicked(self, key: SortKey) -> SortOrder {
        if key == self.key {
            SortOrder { key, direction: self.direction.reversed() }
        } else {
            SortOrder { key, direction: key.start_direction() }
        }
    }
}

/// Sorts an existing index vector (e.g. a filtered subset) in place.
///
/// The sort runs on compact entries (primary key, 8-byte name key, index) so most comparisons touch only
/// these 32 bytes; equal name keys fall back to the full natural comparison.
pub fn sort_indices(l: &Listing, idx: &mut [ItemIx], order: SortOrder, folders: FolderPlacement) {
    sort_indices_ranked(l, idx, order, folders, &ItemVec::new());
}

/// [`sort_indices`] where [`SortKey::Compare`] and [`SortKey::Tags`] sort by `outer_ranks` (by item index, smaller
/// first; items without one last): the compare marks' ranks or [`tag_rank`]s.
pub fn sort_indices_ranked(
    l: &Listing,
    idx: &mut [ItemIx],
    order: SortOrder,
    folders: FolderPlacement,
    outer_ranks: &ItemVec<u64>,
) {
    let ranks = if order.key == SortKey::Type { l.extensions().ranks() } else { ExtTable::default() };
    let mut entries: Vec<SortEntry> = idx
        .iter()
        .map(|&i| {
            let item = &l[i];
            let primary = match order.key {
                SortKey::Name => 0,
                SortKey::Modified => Timestamp::order_key(item.modified),
                SortKey::Created => Timestamp::order_key(item.created),
                SortKey::Accessed => Timestamp::order_key(l.accessed(i)),
                SortKey::Changed => Timestamp::order_key(l.changed(i)),
                SortKey::Size => item.size,
                SortKey::Type => u64::from(ranks[item.ext_id]),
                SortKey::Compare | SortKey::Tags => outer_ranks.get(i).copied().unwrap_or(u64::MAX),
            };
            let group = folders.group(item.kind());
            SortEntry { group, primary, name_key: item.name_key, index: i }
        })
        .collect();
    let cmp = |a: &SortEntry, b: &SortEntry| {
        a.group.cmp(&b.group).then_with(|| {
            let ord = a
                .primary
                .cmp(&b.primary)
                .then_with(|| a.name_key.cmp(&b.name_key))
                .then_with(|| natural_cmp(l.lower(a.index), l.lower(b.index)))
                .then_with(|| a.index.cmp(&b.index));
            order.direction.apply(ord)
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
    index: ItemIx,
}

/// Merges the sorted items `add` into the sorted `idx` (watcher inserts: O(n + k) instead of a full sort).
pub fn merge_sorted(l: &Listing, idx: &mut Vec<ItemIx>, add: &[ItemIx], order: SortOrder, folders: FolderPlacement) {
    if add.is_empty() {
        return;
    }
    let cmp = Comparer::new(l, order, folders);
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
    folders: FolderPlacement,
    /// Extension ranks, only for sorting by type.
    ranks: ExtTable<u32>,
}

impl<'a> Comparer<'a> {
    fn new(listing: &'a Listing, order: SortOrder, folders: FolderPlacement) -> Self {
        let ranks = if order.key == SortKey::Type { listing.extensions().ranks() } else { ExtTable::default() };
        Self { listing, order, folders, ranks }
    }

    fn cmp(&self, x: ItemIx, y: ItemIx) -> Ordering {
        let (ex, ey) = (&self.listing[x], &self.listing[y]);
        let by_kind = self.folders.group(ex.kind()).cmp(&self.folders.group(ey.kind()));
        if by_kind != Ordering::Equal {
            return by_kind;
        }
        let by_key = match self.order.key {
            SortKey::Name => Ordering::Equal,
            SortKey::Modified => ex.modified.cmp(&ey.modified),
            SortKey::Created => ex.created.cmp(&ey.created),
            SortKey::Accessed => self.listing.accessed(x).cmp(&self.listing.accessed(y)),
            SortKey::Changed => self.listing.changed(x).cmp(&self.listing.changed(y)),
            SortKey::Size => ex.size.cmp(&ey.size),
            SortKey::Type => self.ranks[ex.ext_id].cmp(&self.ranks[ey.ext_id]),
            // Items added while sorted by compare marks or tags go by name until the list is sorted again.
            SortKey::Compare | SortKey::Tags => Ordering::Equal,
        };
        let ord =
            by_key.then_with(|| natural_cmp(self.listing.lower(x), self.listing.lower(y))).then_with(|| x.cmp(&y));
        self.order.direction.apply(ord)
    }
}
