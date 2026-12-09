//! A list's order by a column: the items' ranks from the column's sort values ([`ranks`]), and sorting or merging
//! index vectors by them ([`sort`], [`merge`]). One way for every column; a column id no column has sorts by name.

use super::{ColumnRegistry, ColumnSpec, NAME, SortCx};
use filemar_core::settings::{ColumnId, SortOrder};
use filemar_fs::listing::{self, FolderPlacement, ItemIx, ItemVec};

/// The column `key` names (Name for an id no column has).
pub fn column(registry: &ColumnRegistry, key: ColumnId) -> &'static ColumnSpec {
    registry.get(key).unwrap_or(&NAME)
}

/// Every item's rank in the order of column `key` (by item index).
pub fn ranks(registry: &ColumnRegistry, key: ColumnId, cx: &SortCx<'_>) -> ItemVec<u64> {
    let items: Vec<ItemIx> = cx.listing.ixs().collect();
    let mut values = Vec::with_capacity(items.len());
    column(registry, key).cell.sort_values(cx, &items, &mut values);
    listing::ranks(values)
}

/// Sorts `idx` (items of `cx.listing`) by `order`, the folders placed by `folders`.
pub fn sort(
    registry: &ColumnRegistry,
    cx: &SortCx<'_>,
    idx: &mut [ItemIx],
    order: SortOrder,
    folders: FolderPlacement,
) {
    let ranks = ranks(registry, order.key, cx);
    listing::sort_indices(cx.listing, idx, &ranks, order.direction, folders);
}

/// Sorts the new items `add` and merges them into `idx`, which is sorted by `order` already.
pub fn merge(
    registry: &ColumnRegistry,
    cx: &SortCx<'_>,
    idx: &mut Vec<ItemIx>,
    add: &mut [ItemIx],
    order: SortOrder,
    folders: FolderPlacement,
) {
    let ranks = ranks(registry, order.key, cx);
    listing::sort_indices(cx.listing, add, &ranks, order.direction, folders);
    listing::merge_sorted(cx.listing, idx, add, &ranks, order.direction, folders);
}

#[cfg(test)]
mod tests;
