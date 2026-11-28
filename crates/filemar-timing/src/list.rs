//! The list's hot paths as the library crates offer them: building a listing, its name index, sorting by each key,
//! filtering per keystroke and by the chips, the shown order's rebuild, the selection, a watcher batch, grouping, the
//! type chip's extensions.

use crate::data::{self, NOW};
use crate::measure::Bench;
use filemar_fs::listing::{
    Filter, FolderPlacement, GroupBy, ItemIx, ItemMeta, ItemVec, Kind, Listing, MinSize, NameIndex, QuickFilter,
    SortKey, SortOrder, apply_changes, group_tagged, sort_indices, top_extensions,
};
use std::ffi::OsStr;

const FOLDERS: FolderPlacement = FolderPlacement::First;
const BY_NAME: SortOrder = SortOrder { key: SortKey::Name, descending: false };
/// The watcher batch of the performance targets.
const BATCH: usize = 1_000;
const SORTS: [(&str, SortKey, bool); 6] = [
    ("sort name", SortKey::Name, false),
    ("sort name descending", SortKey::Name, true),
    ("sort modified", SortKey::Modified, true),
    ("sort type", SortKey::Type, false),
    ("sort size", SortKey::Size, true),
    ("sort created", SortKey::Created, true),
];
const GROUPS: [(&str, GroupBy); 3] =
    [("group type", GroupBy::Type), ("group modified", GroupBy::Modified), ("group size", GroupBy::Size)];

/// A name index built on its first lookup.
fn name_index(l: &Listing) -> NameIndex {
    let mut index = NameIndex::default();
    let _ = index.lookup(l, OsStr::new(""));
    index
}

pub(crate) fn run(b: &mut Bench, entries: &[(String, ItemMeta)], l: &Listing) {
    let size = l.len();
    b.time("listing build", size, || (), |()| data::listing(entries));
    b.time("name index", size, || (), |()| name_index(l));

    let arena: Vec<ItemIx> = l.ixs().collect();
    for (case, key, descending) in SORTS {
        let order = SortOrder { key, descending };
        b.time(
            case,
            size,
            || arena.clone(),
            |mut ixs| {
                sort_indices(l, &mut ixs, order, FOLDERS);
                ixs
            },
        );
    }
    let mut sorted = arena.clone();
    sort_indices(l, &mut sorted, BY_NAME, FOLDERS);

    // A keystroke in the filter field: the filter compiled for the new text, one pass over the sorted order.
    let none = QuickFilter::default();
    b.time(
        "filter keystroke",
        size,
        || Vec::with_capacity(sorted.len()),
        |mut shown: Vec<ItemIx>| {
            let filter = Filter::new(l, "re", &none);
            shown.extend(sorted.iter().copied().filter(|&i| filter.matches(l, i)));
            shown
        },
    );
    let chips = QuickFilter {
        min_size: MinSize::OneMb,
        kind: Kind::Files,
        extension: Some("jpg".to_owned()),
        ..QuickFilter::default()
    };
    b.time(
        "filter chips",
        size,
        || Vec::with_capacity(sorted.len()),
        |mut shown: Vec<ItemIx>| {
            let filter = Filter::new(l, "", &chips);
            shown.extend(sorted.iter().copied().filter(|&i| filter.matches(l, i)));
            shown
        },
    );

    // Since M7a0 (feature `shown`, off for the timing of commits before it).
    #[cfg(feature = "shown")]
    crate::shown::run(b, l, &sorted);

    if b.wants("watcher batch") {
        let batch = data::changes(l, BATCH, 7);
        b.time(
            "watcher batch 1,000",
            size,
            || (l.clone(), sorted.clone(), name_index(l)),
            |(mut copy, mut order, mut index)| {
                let applied = apply_changes(&mut copy, &mut order, BY_NAME, FOLDERS, &mut index, &batch);
                (copy, order, index, applied)
            },
        );
    }

    let today = chrono::DateTime::from_timestamp(NOW, 0).map(|t| t.date_naive()).unwrap_or_default();
    let no_tags: ItemVec<u64> = ItemVec::default();
    for (case, by) in GROUPS {
        b.time(
            case,
            size,
            || sorted.clone(),
            |mut view| {
                let heads = group_tagged(l, &mut view, by, FOLDERS, today, &no_tags, &[]);
                (view, heads)
            },
        );
    }
    b.time("type chip extensions", size, || (), |()| top_extensions(l, 8));
}
