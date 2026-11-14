//! Copying the answers of virtual file systems (API 0.9) out of the plugin's memory: entries into the compact
//! [`EntryList`], chains, messages and the columns of a level, checked against the ABI's limits.

use crate::protocol::{Entries, EntryList, EntryParts, Provided};
use filemar_plugin_api::abi::{
    self, COLUMN_PLUGIN_PREFIX, ENTRIES_MAX, ENTRY_ALL, ENTRY_COLUMNS, ENTRY_OTHER, FmEntry, FmProvided, FmStr,
    FmStrList,
};

/// Most segments of a chain.
const MAX_SEGMENTS: usize = 4096;
/// Most columns of a level.
const MAX_COLUMNS: usize = 64;

/// # Safety
/// `s` must be valid for the call.
unsafe fn text<'a>(s: FmStr) -> Result<&'a str, String> {
    // SAFETY: forwarded; the borrow is used only while the plugin's answer lives (callers copy at once).
    unsafe { s.as_str() }.map_err(|_| "text is not UTF-8".to_owned())
}

/// # Safety
/// `list` must be valid for the call.
unsafe fn texts(list: FmStrList, max: usize) -> Result<Vec<String>, String> {
    if list.len > max {
        return Err(format!("more than {max} texts in a list"));
    }
    // SAFETY: forwarded.
    unsafe { list.as_slice().iter().map(|&s| text(s).map(str::to_owned)).collect() }
}

/// Copies `count` entries.
///
/// # Safety
/// `ptr` must be null or point to `count` entries readable for the call, everything they point to as well.
pub(crate) unsafe fn copy_entries(ptr: *const FmEntry, count: usize) -> Result<EntryList, String> {
    if count > ENTRIES_MAX || (count > 0 && ptr.is_null()) {
        return Err(format!("more than {ENTRIES_MAX} entries or none given"));
    }
    // SAFETY: forwarded.
    let raw = unsafe { abi::elements(ptr, count) }.ok_or("malformed entries")?;
    let mut list = EntryList::default();
    list.entries.reserve(count);
    for e in raw {
        if e.kind > ENTRY_OTHER || e.flags & !ENTRY_ALL != 0 {
            return Err(format!("an entry of kind {} with flags {:#x}", e.kind, e.flags));
        }
        // SAFETY: forwarded.
        let cells = unsafe { e.cells.as_slice() };
        if cells.len() > MAX_COLUMNS {
            return Err(format!("an entry with more than {MAX_COLUMNS} cells"));
        }
        // SAFETY: forwarded.
        let parts = unsafe {
            EntryParts {
                id: text(e.id)?,
                label: text(e.label)?,
                real_path: text(e.real_path)?,
                icon: text(e.icon)?,
                type_name: text(e.type_name)?,
                tooltip: text(e.tooltip)?,
                kind: e.kind as u8,
                flags: e.flags as u8,
                bytes: e.bytes,
                modified: e.modified,
                created: e.created,
            }
        };
        // SAFETY: forwarded.
        let cells = cells.iter().map(|&c| unsafe { text(c) }).collect::<Result<Vec<_>, _>>()?;
        list.push(parts, cells);
    }
    Ok(list)
}

/// A column an answer may list: a built-in one or `plugin:` and an id (filemar checks that the column exists).
fn valid_column(column: &str) -> bool {
    match column.strip_prefix(COLUMN_PLUGIN_PREFIX) {
        Some(id) => crate::valid_id(id),
        None => ENTRY_COLUMNS.contains(&column),
    }
}

/// The answers of API 0.9 (`DATA_ENTRIES`, `DATA_PENDING`, `DATA_PATH`, `DATA_MESSAGE`); `None` for other kinds.
///
/// # Safety
/// Everything `d` points to must be readable for the call.
pub(crate) unsafe fn copy(d: &FmProvided) -> Option<Result<Provided, String>> {
    // SAFETY: forwarded.
    let copied = unsafe {
        match d.kind {
            abi::DATA_ENTRIES => (|| {
                let columns = texts(d.columns, MAX_COLUMNS)?;
                if let Some(bad) = columns.iter().find(|c| !valid_column(c)) {
                    return Err(format!("unknown column {bad:?}"));
                }
                Ok(Provided::Entries(Box::new(Entries {
                    list: copy_entries(d.entries, d.entry_count)?,
                    status: text(d.caption)?.to_owned(),
                    selected: texts(d.selected, ENTRIES_MAX)?,
                    address: text(d.address)?.to_owned(),
                    title: text(d.title)?.to_owned(),
                    columns,
                })))
            })(),
            abi::DATA_PENDING => Ok(Provided::Pending),
            abi::DATA_PATH => texts(d.segments, MAX_SEGMENTS).map(Provided::Path),
            abi::DATA_MESSAGE => (|| {
                let command = text(d.command)?;
                if !command.is_empty() && !crate::valid_id(command) {
                    return Err(format!("malformed command id {command:?}"));
                }
                Ok(Provided::Message { text: text(d.caption)?.to_owned(), command: command.to_owned() })
            })(),
            _ => return None,
        }
    };
    Some(copied)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_are_copied_with_their_cells_and_bad_ones_refused() {
        let cells = [FmStr::new("c")];
        let entry = FmEntry {
            size: size_of::<FmEntry>(),
            id: FmStr::new("x"),
            label: FmStr::EMPTY,
            kind: abi::ENTRY_FOLDER,
            flags: abi::ENTRY_HAS_SIZE,
            bytes: 7,
            modified: 0,
            created: 0,
            real_path: FmStr::EMPTY,
            icon: FmStr::EMPTY,
            type_name: FmStr::new("Table"),
            tooltip: FmStr::EMPTY,
            cells: FmStrList::new(&cells),
        };
        // SAFETY: `entry` and its strings live for the test.
        let list = unsafe { copy_entries(&entry, 1) }.unwrap();
        assert_eq!((list.id(0), list.label(0), list.cell(0, 0), list.meta(0).0), ("x", "x", "c", 7));
        let bad = FmEntry { kind: 9, ..entry };
        // SAFETY: as above.
        assert!(unsafe { copy_entries(&bad, 1) }.is_err());
        assert!(valid_column("plugin:rows") && valid_column("size") && !valid_column("accessed"));
    }
}
