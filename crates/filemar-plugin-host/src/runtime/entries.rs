//! Copying the answers of virtual file systems (API 0.9) out of the plugin's memory: entries into the compact
//! [`EntryList`], chains, messages and descriptions of levels, checked against the ABI's limits.

use crate::protocol::{EntryList, EntryParts, Level, Provided};
use filemar_plugin_api::abi::{
    self, CHAIN_MAX, ENTRIES_MAX, ENTRY_ALL, ENTRY_OTHER, FmEntry, FmLevel, FmProvided, FmStr, FmStrList,
    PROFILE_COLUMNS_MAX,
};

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
        // SAFETY: forwarded.
        let chain = unsafe { e.chain.as_slice() };
        if cells.len() > PROFILE_COLUMNS_MAX || chain.len() > CHAIN_MAX {
            return Err(format!("an entry with {} cells and a chain of {} segments", cells.len(), chain.len()));
        }
        // SAFETY: forwarded.
        let parts = unsafe {
            EntryParts {
                id: text(e.id)?,
                label: text(e.label)?,
                real_path: text(e.real_path)?,
                icon: text(e.icon)?,
                kind: e.kind as u8,
                flags: e.flags as u8,
                bytes: e.bytes,
                modified: e.modified,
                created: e.created,
            }
        };
        // SAFETY: forwarded.
        let cells = cells.iter().map(|&c| unsafe { text(c) }).collect::<Result<Vec<_>, _>>()?;
        // SAFETY: forwarded.
        let chain = chain.iter().map(|&c| unsafe { text(c) }).collect::<Result<Vec<_>, _>>()?;
        list.push_deep(parts, cells, chain.into_iter());
    }
    Ok(list)
}

/// Copies the description of a chain.
///
/// # Safety
/// `ptr` must be null or point to a description readable for the call, everything it points to as well.
pub(crate) unsafe fn copy_level(ptr: *const FmLevel) -> Result<Level, String> {
    // SAFETY: forwarded; `read_struct` checks the size.
    let l = unsafe { abi::read_struct(ptr) }.ok_or("malformed level")?;
    // SAFETY: forwarded.
    unsafe {
        let profile = text(l.profile)?;
        if !profile.is_empty() && !crate::valid_id(profile) {
            return Err(format!("malformed profile id {profile:?}"));
        }
        Ok(Level {
            title: text(l.title)?.to_owned(),
            address: text(l.address)?.to_owned(),
            status: text(l.status)?.to_owned(),
            profile: profile.to_owned(),
            selected: texts(l.selected, ENTRIES_MAX)?,
        })
    }
}

/// The answers of API 0.9 (`DATA_ENTRIES`, `DATA_LEVEL`, `DATA_PENDING`, `DATA_PATH`, `DATA_MESSAGE`,
/// `DATA_BYTES`); `None` for other kinds.
///
/// # Safety
/// Everything `d` points to must be readable for the call.
pub(crate) unsafe fn copy(d: &FmProvided) -> Option<Result<Provided, String>> {
    // SAFETY: forwarded.
    let copied = unsafe {
        match d.kind {
            abi::DATA_ENTRIES => copy_entries(d.entries, d.entry_count).map(|list| Provided::Entries(Box::new(list))),
            abi::DATA_LEVEL => copy_level(d.level).map(|level| Provided::Level(Box::new(level))),
            abi::DATA_PENDING => Ok(Provided::Pending),
            abi::DATA_PATH => texts(d.segments, CHAIN_MAX).map(Provided::Path),
            abi::DATA_BYTES if d.byte_count > abi::STREAM_CHUNK_MAX || (d.byte_count > 0 && d.bytes.is_null()) => {
                Err(format!("{} bytes in one answer, or none given", d.byte_count))
            }
            abi::DATA_BYTES => {
                let bytes = if d.byte_count == 0 { &[] } else { std::slice::from_raw_parts(d.bytes, d.byte_count) };
                Ok(Provided::Bytes { bytes: bytes.to_vec().into(), end: d.flags & abi::BYTES_END != 0 })
            }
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
    fn entries_are_copied_with_their_cells_and_chain_and_bad_ones_refused() {
        let (cells, chain) = ([FmStr::new("c")], [FmStr::new("deep"), FmStr::new("")]);
        let entry = FmEntry {
            size: size_of::<FmEntry>(),
            id: FmStr::new("x"),
            label: FmStr::EMPTY,
            kind: abi::ENTRY_FOLDER,
            flags: abi::ENTRY_HAS_SIZE | abi::ENTRY_HAS_CHILDREN,
            bytes: 7,
            modified: 0,
            created: 0,
            real_path: FmStr::EMPTY,
            icon: FmStr::EMPTY,
            cells: FmStrList::new(&cells),
            chain: FmStrList::new(&chain),
        };
        // SAFETY: `entry` and its strings live for the test.
        let list = unsafe { copy_entries(&entry, 1) }.unwrap();
        assert_eq!((list.id(0), list.label(0), list.cell(0, 0), list.meta(0).0), ("x", "x", "c", 7));
        assert_eq!(list.chain(0).collect::<Vec<_>>(), ["deep", ""]);
        assert_eq!(u32::from(list.flags(0)), abi::ENTRY_HAS_SIZE | abi::ENTRY_HAS_CHILDREN);
        let bad = FmEntry { kind: 9, ..entry };
        // SAFETY: as above.
        assert!(unsafe { copy_entries(&bad, 1) }.is_err());
    }

    #[test]
    fn a_level_is_copied_and_a_malformed_profile_id_refused() {
        let selected = [FmStr::new("::Vfs:p/f/a")];
        let level = FmLevel {
            size: size_of::<FmLevel>(),
            title: FmStr::new("T"),
            address: FmStr::EMPTY,
            status: FmStr::new("3 rows"),
            profile: FmStr::new("table"),
            selected: FmStrList::new(&selected),
        };
        // SAFETY: `level` and its strings live for the test.
        let copied = unsafe { copy_level(&level) }.unwrap();
        assert_eq!((copied.title.as_str(), copied.profile.as_str(), copied.selected.len()), ("T", "table", 1));
        let bad = FmLevel { profile: FmStr::new("no spaces"), ..level };
        // SAFETY: as above.
        assert!(unsafe { copy_level(&bad) }.is_err());
        // SAFETY: a null pointer.
        assert!(unsafe { copy_level(std::ptr::null()) }.is_err());
    }
}
