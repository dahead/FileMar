# Plan: every column sortable, by one rule

Status: **open**, written 2026-12-08. Not started.

## Goal

Every column of the file list can be sorted by a click on its header and from the "Sort by" menu. Today eight
columns cannot: `Folder`, `Match`, `Status`, `Attributes`, `Dimensions`, `Duration`, `Hash`, `Checksum`; the trash's
"Date deleted" column (`Column::Deleted`) joins them when it gets a column of its own.

## Today

- `filemar_fs::listing::SortKey` is a closed list: `Name`, `Modified`, `Type`, `Size`, `Created`, `Accessed`,
  `Changed`, `Compare`, `Tags`.
- `sort_indices_ranked` takes each item's primary key (a `u64`) from the listing's own fields. Only `Compare` and
  `Tags` sort by values the listing does not hold: the list hands in `outer_ranks: ItemVec<u64>`.
- `rows::header::sort_key(Column) -> Option<SortKey>` answers `None` for the eight columns, so their headers do not
  react.
- `Comparer` (inserting a watcher's new items into a sorted list) answers `Equal` for `Compare` and `Tags`: such an
  item goes by name until the next full sort.

## Design

One rule instead of one hand-written case per column:

- **S1 – a column says what it sorts by.** `Column::sort_value(…)` gives each item's value as a
  `SortValue::{Number(u64), Date(Option<Timestamp>), Text(&str), Rank(u64), Missing}`. The `match` over `Column` is
  exhaustive, so a new column does not compile until it says how it sorts. The values come from where the cell text
  comes from today: the listing for the file's own fields, the list's facts (`RowFacts`) for the rest (the folder of
  a hit, the matched line, the sync state, the trash's deletion date, media facts, hashes).
- **S2 – one sorter.** `SortKey` names a column (`SortKey::Column(Column)`, or `Column` itself takes its place; the
  stored spelling of the existing keys stays readable). The sorter turns the values into the `u64` primary key it
  already sorts by: numbers and dates directly, texts by their rank in natural order, `Missing` last. The special
  cases `Compare` and `Tags` become two columns among the others, and `outer_ranks` goes away as a separate path.
- **S3 – inserts.** `Comparer` compares two items by the same values, so an item added by the watcher lands at its
  place for every key.
- **S4 – values that arrive later.** `Dimensions`, `Duration`, `Status` and `Checksum` are filled by workers. While
  the list is sorted by such a column, an arriving batch of values sorts the list again (once per batch, not per
  item).
- **S5 – the surfaces.** Header clicks for all columns, the "Sort by" menu and its commands built from the columns
  the place shows, the special views' matches over `SortKey`, the default direction per value kind (texts ascending,
  numbers and dates descending).

## Open

- Whether the trash sorts by "Date deleted" by default once that works.
