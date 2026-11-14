//! Virtual file systems in the Rust SDK (API 0.9, [`crate::abi::vfs`]): the entries of a level ([`Entry`],
//! [`Entries`]) and turning them into the ABI's structs.

use crate::abi::{self, FmEntry, FmStr, FmStrList};

/// What an entry is ([`crate::abi::FmEntry::kind`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum EntryKind {
    #[default]
    File = abi::ENTRY_FILE,
    /// Entered by filemar: its id is appended to the chain and the plugin asked for that level.
    Folder = abi::ENTRY_FOLDER,
    Link = abi::ENTRY_LINK,
    Other = abi::ENTRY_OTHER,
}

/// One entry of a level; see [`crate::abi::FmEntry`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    /// Unique in its level and stable across restarts; any string.
    pub id: String,
    /// The shown name; empty: the id.
    pub label: String,
    pub kind: EntryKind,
    pub hidden: bool,
    /// Size in bytes; `None`: an empty cell.
    pub size: Option<u64>,
    /// Seconds since the Unix epoch; `None`: an empty cell.
    pub modified: Option<i64>,
    pub created: Option<i64>,
    /// The full path of a real file or folder the entry stands for; empty: none.
    pub real_path: String,
    /// Id of one of the plugin's icons; empty: by the extension, a folder icon for folders.
    pub icon: String,
    /// The Type column's text; empty: filemar's.
    pub type_name: String,
    pub tooltip: String,
    /// Texts of the plugin's own columns the answer lists, in their order.
    pub cells: Vec<String>,
}

impl Entry {
    /// A file entry.
    pub fn file(id: impl Into<String>) -> Entry {
        Entry { id: id.into(), ..Entry::default() }
    }

    /// A folder entry.
    pub fn folder(id: impl Into<String>) -> Entry {
        Entry { id: id.into(), kind: EntryKind::Folder, ..Entry::default() }
    }
}

/// The entries of a level ([`crate::Provided::Entries`]) or a batch of them ([`crate::Host::set_entries`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entries {
    pub entries: Vec<Entry>,
    /// The status bar text; may be empty.
    pub status: String,
    /// Ids of entries to select once shown (usually only for [`crate::ProvideReason::First`]).
    pub selected: Vec<String>,
    /// The address bar's text; empty: the scheme, `://` and the segments joined by the folder's separator.
    pub address: String,
    /// The level's name (tab, window title, breadcrumb); empty: its last segment, else the folder's title.
    pub title: String,
    /// The shown columns in their order: `"name"`, `"size"`, `"modified"`, `"created"`, `"type"` and
    /// `"plugin:<id>"` for the plugin's own; empty: none.
    pub columns: Vec<String>,
}

/// The ABI form of entries; holds the borrowed lists of cells, so it must outlive the [`FmEntry`]s.
pub(crate) struct RawEntries {
    _cells: Vec<Vec<FmStr>>,
    pub entries: Vec<FmEntry>,
}

/// Borrows `entries` as [`FmEntry`]s.
pub(crate) fn raw_entries(entries: &[Entry]) -> RawEntries {
    let cells: Vec<Vec<FmStr>> = entries.iter().map(|e| e.cells.iter().map(|c| FmStr::new(c)).collect()).collect();
    let raw = entries
        .iter()
        .zip(&cells)
        .map(|(e, cells)| {
            let has = |on: bool, flag: u32| if on { flag } else { 0 };
            FmEntry {
                size: size_of::<FmEntry>(),
                id: FmStr::new(&e.id),
                label: FmStr::new(&e.label),
                kind: e.kind as u32,
                flags: has(e.hidden, abi::ENTRY_HIDDEN)
                    | has(e.size.is_some(), abi::ENTRY_HAS_SIZE)
                    | has(e.modified.is_some(), abi::ENTRY_HAS_MODIFIED)
                    | has(e.created.is_some(), abi::ENTRY_HAS_CREATED),
                bytes: e.size.unwrap_or(0),
                modified: e.modified.unwrap_or(0),
                created: e.created.unwrap_or(0),
                real_path: FmStr::new(&e.real_path),
                icon: FmStr::new(&e.icon),
                type_name: FmStr::new(&e.type_name),
                tooltip: FmStr::new(&e.tooltip),
                // The vector of cells moves into `RawEntries` unchanged, so its buffer stays where it is.
                cells: FmStrList::new(cells),
            }
        })
        .collect();
    RawEntries { _cells: cells, entries: raw }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ProvideReason;
    use crate::abi::{FmProvideRequest, FmProvided};
    use crate::provide::{ProvideRequest, Provided, with_raw};

    /// # Safety
    /// `s` must be valid for the call.
    unsafe fn text(s: FmStr) -> String {
        // SAFETY: forwarded.
        unsafe { s.as_str() }.unwrap().to_owned()
    }

    /// # Safety
    /// `l` must be valid for the call.
    unsafe fn texts(l: FmStrList) -> Vec<String> {
        // SAFETY: forwarded.
        unsafe { l.as_slice().iter().map(|&s| text(s)).collect() }
    }

    #[test]
    fn a_request_carries_the_chain_and_the_job() {
        let segments = [FmStr::new(".."), FmStr::new(""), FmStr::new("a/b")];
        let raw = FmProvideRequest {
            size: size_of::<FmProvideRequest>(),
            provider: FmStr::new("remote"),
            kind: abi::PROVIDER_FOLDER,
            path: FmStr::EMPTY,
            extension: FmStr::EMPTY,
            pixels: 0,
            paths: FmStrList::EMPTY,
            argument: FmStr::EMPTY,
            reason: abi::PROVIDE_RESOLVE,
            text: FmStr::new("../x"),
            segments: FmStrList::new(&segments),
            job: 42,
        };
        // SAFETY: `raw` and its strings live for the test.
        let request = unsafe { ProvideRequest::from_raw(&raw) }.unwrap();
        assert_eq!(request.segments, ["..", "", "a/b"]);
        assert_eq!((request.reason, request.job, request.text), (Some(ProvideReason::Resolve), 42, "../x"));
    }

    #[test]
    fn entries_reach_the_abi_with_their_flags_and_cells() {
        let entry = Entry {
            id: "id/1".into(),
            label: "One".into(),
            kind: EntryKind::Folder,
            size: Some(5),
            created: Some(-3),
            cells: vec!["x".into(), "y".into()],
            ..Entry::default()
        };
        let entries = Entries {
            entries: vec![entry, Entry::file("two")],
            columns: vec!["name".into(), "plugin:c".into()],
            title: "Level".into(),
            ..Entries::default()
        };
        let seen = with_raw(&Provided::Entries(entries), |raw: &FmProvided| {
            // SAFETY: `raw` and what it points to live for this closure.
            unsafe {
                let list: Vec<FmEntry> = abi::elements(raw.entries, raw.entry_count).unwrap().collect();
                let first = list[0];
                assert_eq!((text(first.id), text(first.label), first.kind), ("id/1".into(), "One".into(), 1));
                assert_eq!(first.flags, abi::ENTRY_HAS_SIZE | abi::ENTRY_HAS_CREATED);
                assert_eq!((first.bytes, first.created, texts(first.cells)), (5, -3, vec!["x".into(), "y".into()]));
                assert_eq!(list[1].flags, 0);
                (raw.kind, texts(raw.columns), text(raw.title))
            }
        });
        assert_eq!(seen, Some((abi::DATA_ENTRIES, vec!["name".into(), "plugin:c".into()], "Level".into())));
        let path = with_raw(&Provided::Path(vec!["a".into(), String::new()]), |raw| {
            // SAFETY: as above.
            (raw.kind, unsafe { texts(raw.segments) })
        });
        assert_eq!(path, Some((abi::DATA_PATH, vec!["a".into(), String::new()])));
        let message = Provided::Message { text: "Not connected".into(), command: "connect".into() };
        // SAFETY: as above.
        let message = with_raw(&message, |raw| unsafe { (raw.kind, text(raw.caption), text(raw.command)) });
        assert_eq!(message, Some((abi::DATA_MESSAGE, "Not connected".into(), "connect".into())));
    }
}
