//! The views' table builds in filemar-scenes over the same listing: the timeline's skyline, the library's shelves,
//! the space view's spans and treemap (its icicle lays out only the bars in view, whatever the list's size), the
//! calendar's day counts, the metro map of the list's folders, and the landscape's scan (of an in-memory tree) and
//! scene.

use crate::data::NOW;
use crate::measure::Bench;
use crate::reader::MemoryTree;
use filemar_fs::control::Control;
use filemar_fs::listing::{FolderPlacement, ItemIx, Listing, SortKey, SortOrder, sort_indices};
use filemar_scenes::calendar::{DateKind, Table, dates_of};
use filemar_scenes::library::{Shelf, rows, spine};
use filemar_scenes::metro::{Metrics, Orientation, layout};
use filemar_scenes::scape::{self, LIMITS, MAX_ROOT_DIRS, Node, RootEntry, Tree};
use filemar_scenes::space::{Spans, TreemapFrame, flat, treemap_layout};
use filemar_scenes::timeline::{Skyline, TimeUnit};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

const BY_NAME: SortOrder = SortOrder { key: SortKey::Name, descending: false };
/// The views' sizes and spacings, as the app's theme has them for a 1600 × 1000 view.
const AREA: [f32; 4] = [0.0, 0.0, 1600.0, 1000.0];
const PITCH: f32 = 22.0;
const JUMP_SHARE: f32 = 0.7;
const SHELF_ROOM: f32 = 1500.0;
const SPINE_MIN: f32 = 14.0;
const SPINE_MAX: f32 = 40.0;
const SPINE_GAP: f32 = 2.0;
const GLYPH: f32 = 7.0;
const LABEL_MAX: f32 = 170.0;
const METRO: Metrics = Metrics {
    top_gap: 240.0,
    level_gap: 200.0,
    sibling_gap: 16.0,
    top_radius: 13.0,
    stop_radius: 9.0,
    label_gap: 10.0,
    label_height: 16.0,
    fold: 8,
};
const TREEMAP: TreemapFrame = TreemapFrame { levels: 4, strip: 18.0, pad: 2.0, open_min: 40.0, area_min: 12.0 };

pub(crate) fn run(b: &mut Bench, l: &Listing) {
    let size = l.len();
    let root = Path::new("/timing");
    let mut sorted: Vec<ItemIx> = l.ixs().collect();
    sort_indices(l, &mut sorted, BY_NAME, FolderPlacement::First);

    // Timeline: the shown items' dates and classes into towers of months, weighed, placed.
    let times: Vec<i64> = sorted.iter().map(|&i| l[i].modified).collect();
    let classes: Vec<u8> = sorted.iter().map(|&i| (l[i].ext_id % 8) as u8).collect();
    let mut sky = Skyline::default();
    b.time(
        "timeline skyline",
        size,
        || (),
        |()| {
            sky.build(&times, &classes, TimeUnit::Months);
            sky.weigh(|_| 1.0);
            sky.place(PITCH, PITCH * JUMP_SHARE);
            sky.length()
        },
    );

    // Library: a shelf of the listing (sorted, volumes ranked) broken into rows.
    b.time(
        "library shelf",
        size,
        || l.clone(),
        |copy| {
            let shelf = Shelf::new(copy, BY_NAME);
            let widths = shelf.order.iter().map(|&i| spine(shelf.listing[i].size, SPINE_MIN, SPINE_MAX));
            let mut starts = Vec::new();
            rows(widths, SHELF_ROOM, SPINE_GAP, &mut starts);
            (shelf, starts)
        },
    );

    // Space: the listing as a flat usage tree (largest first), its spans and a treemap of it.
    let mut by_size: Vec<ItemIx> = sorted.clone();
    sort_indices(l, &mut by_size, SortOrder { key: SortKey::Size, descending: true }, FolderPlacement::First);
    let usage =
        || flat(PathBuf::from(root), by_size.iter().map(|&i| (l.os_name(i).to_owned(), l[i].size, l[i].is_dir())));
    b.time("space tree", size, || (), |()| usage());
    let tree = usage();
    b.time("space spans", size, || (), |()| Spans::new(&tree));
    b.time("space treemap", size, Vec::new, |mut cells| {
        treemap_layout(&tree, 0, AREA, TREEMAP, &mut cells);
        cells
    });

    // Calendar: the files' dates counted per day.
    b.time(
        "calendar table",
        size,
        || (),
        |()| {
            let files = sorted.iter().filter(|&&i| !l[i].is_dir());
            let table = Table::flat(
                PathBuf::from(root),
                files.map(|&i| (l.os_name(i), l[i].size, dates_of(l[i].modified, l[i].created, l.accessed(i)))),
            );
            let today =
                table.counts(DateKind::Modified).get(filemar_scenes::calendar::day_of_time(NOW).unwrap_or_default());
            (table, today)
        },
    );

    // Metro: the list's folders as the stations below the top, unfolded (every folder a station).
    let folders: Vec<&OsStr> = sorted.iter().filter(|&&i| l[i].is_dir()).map(|&i| l.os_name(i)).collect();
    b.time("metro tree", size, || (), |()| Tree::flat(OsStr::new("timing"), folders.iter().copied()));
    let metro = Tree::flat(OsStr::new("timing"), folders.iter().copied());
    let labels: Vec<f32> = (0..metro.nodes().len() as u32)
        .map(|n| (metro.name(n).chars().count() as f32 * GLYPH).min(LABEL_MAX))
        .collect();
    b.time("metro map", size, || (), |()| layout(&metro, &labels, Some(0), &[0], Orientation::LeftRight, &METRO));

    // Landscape: the scan below the list's first folders (an in-memory tree), then the scene of the list.
    let tops: Vec<&OsStr> = folders.iter().copied().take(MAX_ROOT_DIRS).collect();
    let reader = MemoryTree::new(root);
    let scan = || scape::scan(root, &tops, &reader, LIMITS, Control::never());
    b.time("landscape scan", size, || (), |()| scan());
    let Ok(scanned) = scan() else { return };
    let entries: Vec<RootEntry<'_>> = sorted
        .iter()
        .map(|&i| RootEntry {
            name: l.name(i),
            size: l[i].size,
            modified: l[i].modified,
            folder: l[i].is_dir(),
            flags: if l[i].is_hidden() { Node::HIDDEN } else { 0 },
        })
        .collect();
    b.time("landscape scene", size, || (), |()| scape::build(&entries[..], Some(&scanned), NOW));
}
