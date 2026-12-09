//! The order by ranks against the rules of the sort keys it replaced: for every key that needs nothing beside the
//! listing, both directions and both folder placements, the columns sort a reference listing exactly as the key
//! did (folders apart, the key's value, then the natural name, then the index; descending turns all but the
//! folders), and merging new items gives the same order as sorting them all.

use super::{merge, sort};
use crate::columns::{ACCESSED, CHANGED, CREATED, ColumnRegistry, MODIFIED, NAME, SIZE, SortCx, TYPE};
use filemar_core::settings::{ColumnId, SortOrder};
use filemar_fs::listing::{FolderPlacement, ItemIx, ItemKind, ItemMeta, Listing, SortDirection, natural_cmp};
use filemar_fs::time::Timestamp;
use std::cmp::Ordering;

static REGISTRY: ColumnRegistry = ColumnRegistry::new(&[&NAME, &TYPE, &SIZE, &MODIFIED, &CREATED, &ACCESSED, &CHANGED]);

/// Names that test the natural order (digits, case, equal prefixes) with sizes and times that tie and differ.
fn reference() -> Listing {
    let mut l = Listing::default();
    let time = |s: i64| Timestamp::from_unix(s);
    let entries: [(&str, ItemKind, u64, Option<i64>); 14] = [
        ("file10.txt", ItemKind::File, 300, Some(50)),
        ("file2.txt", ItemKind::File, 300, Some(40)),
        ("File1.TXT", ItemKind::File, 10, None),
        ("b.rs", ItemKind::File, 999, Some(40)),
        ("a.rs", ItemKind::File, 0, Some(70)),
        ("Zeta", ItemKind::Folder, 0, Some(10)),
        ("alpha", ItemKind::Folder, 4096, Some(90)),
        ("link", ItemKind::Link { to_folder: true }, 0, Some(20)),
        ("filelink", ItemKind::Link { to_folder: false }, 5, Some(30)),
        ("noext", ItemKind::File, 77, Some(60)),
        ("archive.tar.gz", ItemKind::File, 77, Some(60)),
        ("image.png", ItemKind::File, 1_000_000, Some(-5)),
        ("image2.PNG", ItemKind::File, 1_000_000, Some(-5)),
        ("README", ItemKind::File, 12, Some(80)),
    ];
    for (k, (name, kind, size, secs)) in entries.into_iter().enumerate() {
        let shift = k as i64;
        let meta = ItemMeta {
            kind,
            size,
            modified: secs.and_then(time),
            created: secs.and_then(|s| time(1000 - s)),
            accessed: time(shift * 7 % 5),
            changed: secs.and_then(|s| time(s * shift % 11)),
            ..ItemMeta::default()
        };
        l.push_str(name, meta);
    }
    l
}

/// The value a key sorted by before the columns, per item.
fn old_primary(l: &Listing, key: ColumnId, i: ItemIx) -> u64 {
    let item = &l[i];
    match key {
        k if k == ColumnId::MODIFIED => Timestamp::order_key(item.modified),
        k if k == ColumnId::CREATED => Timestamp::order_key(item.created),
        k if k == ColumnId::ACCESSED => Timestamp::order_key(l.accessed(i)),
        k if k == ColumnId::CHANGED => Timestamp::order_key(l.changed(i)),
        k if k == ColumnId::SIZE => item.size,
        k if k == TYPE.id => u64::from(l.extensions().ranks()[item.ext_id]),
        _ => 0,
    }
}

/// The order the sort keys gave.
fn old_order(l: &Listing, order: SortOrder, folders: FolderPlacement) -> Vec<ItemIx> {
    let group = |i: ItemIx| {
        let folder = l[i].kind().is_folder();
        match folders {
            FolderPlacement::First => u8::from(!folder),
            FolderPlacement::Last => u8::from(folder),
        }
    };
    let mut items: Vec<ItemIx> = l.ixs().collect();
    items.sort_by(|&a, &b| {
        group(a).cmp(&group(b)).then_with(|| {
            let ord: Ordering = old_primary(l, order.key, a)
                .cmp(&old_primary(l, order.key, b))
                .then_with(|| natural_cmp(l.lower(a), l.lower(b)))
                .then_with(|| a.cmp(&b));
            order.direction.apply(ord)
        })
    });
    items
}

fn orders() -> impl Iterator<Item = (SortOrder, FolderPlacement)> {
    let keys = [NAME.id, TYPE.id, SIZE.id, MODIFIED.id, CREATED.id, ACCESSED.id, CHANGED.id];
    let directions = [SortDirection::Ascending, SortDirection::Descending];
    let placements = [FolderPlacement::First, FolderPlacement::Last];
    keys.into_iter().flat_map(move |key| {
        directions.into_iter().flat_map(move |direction| {
            placements.into_iter().map(move |folders| (SortOrder { key, direction }, folders))
        })
    })
}

#[test]
fn columns_sort_as_the_sort_keys_did() {
    let l = reference();
    let cx = SortCx { listing: &l, list: None };
    for (order, folders) in orders() {
        let mut items: Vec<ItemIx> = l.ixs().collect();
        sort(&REGISTRY, &cx, &mut items, order, folders);
        assert_eq!(items, old_order(&l, order, folders), "{order:?}, {folders:?}");
    }
}

#[test]
fn merging_new_items_sorts_as_sorting_all() {
    let l = reference();
    let cx = SortCx { listing: &l, list: None };
    for (order, folders) in orders() {
        let (mut old, mut new): (Vec<ItemIx>, Vec<ItemIx>) = l.ixs().partition(|i| i.as_usize() % 3 != 1);
        sort(&REGISTRY, &cx, &mut old, order, folders);
        merge(&REGISTRY, &cx, &mut old, &mut new, order, folders);
        assert_eq!(old, old_order(&l, order, folders), "{order:?}, {folders:?}");
    }
}

#[test]
fn an_unknown_column_sorts_by_name() {
    let l = reference();
    let cx = SortCx { listing: &l, list: None };
    let unknown = SortOrder { key: ColumnId::new("Later"), direction: SortDirection::Ascending };
    let mut items: Vec<ItemIx> = l.ixs().collect();
    sort(&REGISTRY, &cx, &mut items, unknown, FolderPlacement::First);
    let by_name = SortOrder { key: ColumnId::NAME, ..unknown };
    assert_eq!(items, old_order(&l, by_name, FolderPlacement::First));
}
