//! Sorting on index vectors – items are never moved.
//!
//! Rules (as in Explorer): folders come before files (or after them, [`FolderPlacement::Last`]), also when sorting
//! descending; within a group the item's rank in the sorted column decides ([`ranks`], from the values the column
//! gives), ties are broken by the natural name order; descending reverses rank and tie-breaker.

use super::{ItemIx, ItemKind, ItemVec, Listing, SortValue};
use filemar_i18n::{Choice, tr_mark};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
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
    /// The items' tags in tag list order (items without tags last), see [`crate::tags::TagSet::rank`].
    Tags,
}

impl SortKey {
    /// The key's name (message id), in the settings and the Sort by menu.
    pub const fn label(self) -> &'static str {
        match self {
            SortKey::Name => tr_mark!("common.name"),
            SortKey::Modified => tr_mark!("common.date_modified"),
            SortKey::Type => tr_mark!("common.type"),
            SortKey::Size => tr_mark!("common.size"),
            SortKey::Created => tr_mark!("common.date_created"),
            SortKey::Accessed => tr_mark!("common.date_accessed"),
            SortKey::Changed => tr_mark!("common.date_changed"),
            SortKey::Compare => tr_mark!("list.compare_column"),
            SortKey::Tags => tr_mark!("common.tags"),
        }
    }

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
    /// The direction's name (message id), in the settings and the Sort by menu.
    pub const fn label(self) -> &'static str {
        match self {
            SortDirection::Ascending => tr_mark!("cmd.ascending"),
            SortDirection::Descending => tr_mark!("cmd.descending"),
        }
    }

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
    /// The placement's name (message id), in the settings and the Sort by menu.
    pub const fn label(self) -> &'static str {
        match self {
            FolderPlacement::First => tr_mark!("cmd.folders_first"),
            FolderPlacement::Last => tr_mark!("cmd.files_first"),
        }
    }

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

/// Sorting by the compare marks is chosen by the compare column, not offered with the other keys.
impl Choice for SortKey {
    const ALL: &'static [SortKey] = &[
        SortKey::Name,
        SortKey::Modified,
        SortKey::Type,
        SortKey::Size,
        SortKey::Created,
        SortKey::Accessed,
        SortKey::Changed,
        SortKey::Tags,
    ];

    fn label(self) -> &'static str {
        SortKey::label(self)
    }
}

impl Choice for SortDirection {
    const ALL: &'static [SortDirection] = &[SortDirection::Ascending, SortDirection::Descending];

    fn label(self) -> &'static str {
        SortDirection::label(self)
    }
}

impl Choice for FolderPlacement {
    const ALL: &'static [FolderPlacement] = &[FolderPlacement::First, FolderPlacement::Last];

    fn label(self) -> &'static str {
        FolderPlacement::label(self)
    }
}

/// Every item's rank (by item index) from the values a column gives for them: numbers as they are, texts by their
/// place in natural order (case ignored; equal texts share a rank), missing values after every other. A column gives
/// one kind of value: numbers, or texts.
pub fn ranks<'a>(values: Vec<SortValue<'a>>) -> ItemVec<u64> {
    let mut texts: Vec<(usize, Cow<'a, str>)> = Vec::new();
    let mut ranks: Vec<u64> = Vec::with_capacity(values.len());
    for (ix, value) in values.into_iter().enumerate() {
        ranks.push(match value {
            SortValue::Number(n) => n,
            SortValue::Missing => u64::MAX,
            SortValue::Text(text) => {
                texts.push((ix, lowercase(text)));
                0
            }
        });
    }
    if texts.len() >= PARALLEL_THRESHOLD {
        texts.par_sort_unstable_by(|a, b| natural_cmp(&a.1, &b.1));
    } else {
        texts.sort_unstable_by(|a, b| natural_cmp(&a.1, &b.1));
    }
    let mut rank = 0;
    for k in 0..texts.len() {
        if k > 0 && texts[k - 1].1 != texts[k].1 {
            rank += 1;
        }
        ranks[texts[k].0] = rank;
    }
    ItemVec::from_vec(ranks)
}

/// `text` in lowercase, borrowed when it is already.
fn lowercase(text: Cow<'_, str>) -> Cow<'_, str> {
    if text.chars().any(char::is_uppercase) { Cow::Owned(text.to_lowercase()) } else { text }
}

/// Sorts an existing index vector (e.g. a filtered subset) in place by `ranks` (by item index, smaller first; an
/// item past its end ranks last), then by natural name order; `direction` turns both.
///
/// The sort runs on compact entries (rank, 8-byte name key, index) so most comparisons touch only these 32 bytes;
/// equal name keys fall back to the full natural comparison.
pub fn sort_indices(
    l: &Listing,
    idx: &mut [ItemIx],
    ranks: &ItemVec<u64>,
    direction: SortDirection,
    folders: FolderPlacement,
) {
    let mut entries: Vec<SortEntry> = idx
        .iter()
        .map(|&i| {
            let item = &l[i];
            let primary = ranks.get(i).copied().unwrap_or(u64::MAX);
            SortEntry { group: folders.group(item.kind()), primary, name_key: item.name_key, index: i }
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
            direction.apply(ord)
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

struct SortEntry {
    group: u8,
    primary: u64,
    name_key: [u64; 2],
    index: ItemIx,
}

/// Merges the sorted items `add` into the sorted `idx` (watcher inserts: O(n + k) instead of a full sort), both
/// sorted by `ranks` as [`sort_indices`] sorts.
pub fn merge_sorted(
    l: &Listing,
    idx: &mut Vec<ItemIx>,
    add: &[ItemIx],
    ranks: &ItemVec<u64>,
    direction: SortDirection,
    folders: FolderPlacement,
) {
    if add.is_empty() {
        return;
    }
    let rank = |i: ItemIx| ranks.get(i).copied().unwrap_or(u64::MAX);
    let cmp = |x: ItemIx, y: ItemIx| {
        let by_kind = folders.group(l[x].kind()).cmp(&folders.group(l[y].kind()));
        if by_kind != Ordering::Equal {
            return by_kind;
        }
        let ord = rank(x).cmp(&rank(y)).then_with(|| natural_cmp(l.lower(x), l.lower(y))).then_with(|| x.cmp(&y));
        direction.apply(ord)
    };
    let old = std::mem::take(idx);
    idx.reserve(old.len() + add.len());
    let (mut a, mut b) = (0, 0);
    while a < old.len() && b < add.len() {
        if cmp(add[b], old[a]) == Ordering::Less {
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

#[cfg(test)]
mod tests;
