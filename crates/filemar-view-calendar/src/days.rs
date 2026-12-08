//! The selected days and their files: the days, the files changed on them (files of the table the day list shows,
//! newest first) with what they were found for ([`RangeKey`]) and a count of their changes, the list item of each
//! of them, and the selected days' files read on their own for a table that could not keep every file.

use crate::model::{DayRange, FileId, Table};
use filemar_fs::listing::{DateKind, ItemIx};
use filemar_view::built::{Built, ViewStamp};
use filemar_view::core::IndexStamp;
use filemar_view::view_cx::{ViewMut, ViewRead};
use std::sync::Arc;

/// What the selected days' files were found for: the table (counted by arrival), the date and the days.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct RangeKey {
    pub(crate) table: u64,
    pub(crate) kind: DateKind,
    pub(crate) days: DayRange,
}

impl RangeKey {
    /// Whether `other` holds the same date and days (only the table may differ).
    fn same_days(self, other: RangeKey) -> bool {
        (self.kind, self.days) == (other.kind, other.days)
    }
}

/// What the rows' list items were found for: the files (counted by their changes) and the list as it was shown.
#[derive(Clone, Copy, PartialEq)]
struct ItemsKey {
    files: u64,
    list: ViewStamp,
}

/// What the files of a table taken from the list's items stand for: that table (counted by arrival) and the items
/// it was taken from.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct FlatKey {
    pub(super) table: u64,
    pub(super) items: IndexStamp,
}

/// The selected days' files read on their own, and what for.
struct OwnTable {
    key: RangeKey,
    table: Arc<Table>,
}

#[derive(Default)]
pub(super) struct Days {
    range: Option<DayRange>,
    files: Vec<FileId>,
    key: Option<RangeKey>,
    version: u64,
    /// The list item of every file in `files` (`None`: a file below a subfolder), and what it was found for.
    items: Built<ItemsKey, Vec<Option<ItemIx>>>,
    /// The list item of each file of a table taken from the list's items, in the table's order: search hits can
    /// share a name, so they are not found by name.
    flat: Built<FlatKey, Vec<ItemIx>>,
    own_table: Option<OwnTable>,
}

impl Days {
    pub(super) fn range(&self) -> Option<DayRange> {
        self.range
    }

    /// Selects `days`; their files are found by the next [`Days::begin`].
    pub(super) fn set_range(&mut self, days: DayRange) {
        self.range = Some(days);
    }

    pub(super) fn files(&self) -> &[FileId] {
        &self.files
    }

    /// What the files were found for.
    pub(super) fn key(&self) -> Option<RangeKey> {
        self.key
    }

    /// The files are found again at the next sync.
    pub(super) fn forget_key(&mut self) {
        self.key = None;
    }

    /// No days or no table: the files go.
    pub(super) fn clear_files(&mut self) {
        if !self.files.is_empty() {
            self.files.clear();
            self.version += 1;
        }
    }

    /// Another folder: no days are selected.
    pub(super) fn reset(&mut self) {
        (self.range, self.key, self.own_table) = (None, None, None);
        self.files.clear();
        self.version += 1;
    }

    /// The files of `key`'s days are found: returns the emptied list to fill.
    pub(super) fn begin(&mut self, key: RangeKey) -> &mut Vec<FileId> {
        self.key = Some(key);
        self.files.clear();
        self.version += 1;
        &mut self.files
    }

    /// Whether `key` holds the same date and days as the files found last (only the table differs).
    pub(super) fn same_days(&self, key: RangeKey) -> bool {
        self.key.is_some_and(|k| k.same_days(key))
    }

    /// The table the files come from: `table` (the whole one), or the selected days' own.
    pub(super) fn list_table<'a>(&'a self, table: Option<&'a Arc<Table>>) -> Option<&'a Arc<Table>> {
        let table = table?;
        if table.complete() {
            return Some(table);
        }
        self.own_table.as_ref().filter(|own| self.key == Some(own.key)).map(|own| &own.table)
    }

    /// The selected days' own table read for `key`.
    pub(super) fn own_table(&self, key: RangeKey) -> Option<Arc<Table>> {
        self.own_table.as_ref().filter(|own| own.key == key).map(|own| own.table.clone())
    }

    /// The selected days' own table arrived; the files are found again in it.
    pub(super) fn set_own_table(&mut self, key: RangeKey, table: Arc<Table>) {
        self.own_table = Some(OwnTable { key, table });
        self.key = None;
    }

    pub(super) fn drop_own_table(&mut self) {
        self.own_table = None;
    }

    /// The table of `key` was taken from the list's `files`, in their order.
    pub(super) fn set_flat(&mut self, key: FlatKey, files: Vec<ItemIx>) {
        self.flat.set(key, files);
    }

    /// Lets the files of a table taken from the list's items go, if the table of arrival `tables` is one; returns
    /// whether it was.
    pub(super) fn forget_flat(&mut self, tables: u64) -> bool {
        if self.flat.key().is_none_or(|k| k.table != tables) {
            return false;
        }
        self.flat.forget();
        self.items.forget();
        self.key = None;
        self.files.clear();
        self.version += 1;
        true
    }

    /// Finds the list item of every file in the shown folder again after new files or a change of the list
    /// (`table`: the day list's table, of arrival `tables`).
    pub(super) fn sync_items(&mut self, vcx: &mut ViewMut<'_>, table: Option<Arc<Table>>, tables: u64) {
        let key = ItemsKey { files: self.version, list: vcx.core.view_stamp() };
        let Some(items) = self.items.rebuild(key) else { return };
        items.clear();
        items.resize(self.files.len(), None);
        let Some(table) = table else { return };
        if self.flat.key().is_some_and(|k| k.table == tables) {
            // Taken from the list's items: an older list's items stand for nothing now, removed search hits neither.
            let stamp = vcx.core.content().index_stamp();
            let Some(flat) = self.flat.get(FlatKey { table: tables, items: stamp }) else { return };
            for (item, &f) in items.iter_mut().zip(&self.files) {
                *item = flat.get(f.index()).and_then(|&i| vcx.core.content().resolve(stamp.at(i)));
            }
            return;
        }
        for (k, &f) in self.files.iter().enumerate() {
            if !table.file(f).folder().is_root() {
                continue;
            }
            let item = vcx.core.content_mut().lookup(table.os_name(f));
            // A hidden item the list does not show is picked instead.
            if let Some(i) = item.filter(|&i| vcx.core.shown().show_hidden() || !vcx.core.listing().item(i).is_hidden())
            {
                items[k] = Some(i);
            }
        }
    }

    /// The list item of every row (`None`: a file below a subfolder), while they were found for the list as it is
    /// now; `None` between a change of the list and the next paint.
    pub(super) fn row_items(&self, vcx: &ViewRead<'_>) -> Option<&[Option<ItemIx>]> {
        self.items.get(ItemsKey { files: self.version, list: vcx.core.view_stamp() }).map(Vec::as_slice)
    }
}
