//! Virtual file systems in the Rust SDK (API 0.9, [`crate::abi::vfs`]): the entries of a level ([`Entry`]), its
//! description ([`LevelInfo`]), profiles ([`Profile`]), addresses ([`Address`]) and turning them into the ABI's
//! structs.

use crate::abi::{self, FmEntry, FmLevel, FmStr, FmStrList};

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
    /// Unique in its level together with `chain` and stable across restarts; any string.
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
    /// Texts of the plugin's own columns the level's profile lists, in their order.
    pub cells: Vec<String>,
    /// The segments between the asked level and the entry when it lies deeper (a search match); empty: in the
    /// level. Its address is the level, this chain and its id.
    pub chain: Vec<String>,
    /// The entry has children the navigation pane's tree can show.
    pub has_children: bool,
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

/// The description of a chain ([`crate::Provided::Level`], [`crate::Host::level_changed`]); see
/// [`crate::abi::FmLevel`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LevelInfo {
    /// Its name (tab, window title, breadcrumb); empty: its last segment, else the folder's title.
    pub title: String,
    /// The address bar's text; empty: the scheme, `://` and the segments joined by the folder's separator.
    pub address: String,
    /// The status bar text; may be empty.
    pub status: String,
    /// Id of one of the plugin's profiles; empty: the folder's.
    pub profile: String,
    /// Addresses of entries ([`crate::Host::entries_path`]) to select; empty: the selection stays.
    pub selected: Vec<String>,
}

/// What a level offers ([`crate::Host::register_profile`]); see [`crate::abi::FmProfile`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Profile<'a> {
    pub id: &'a str,
    /// The shown columns in their order: `"name"`, `"size"`, `"modified"`, `"created"`, `"type"`, `"folder"` and
    /// `"plugin:<id>"` for the plugin's own.
    pub columns: &'a [&'a str],
    /// The sort column on the first show of a level with this profile (one of `columns`); empty: the list's.
    pub sort: &'a str,
    pub descending: bool,
    /// The id of one of the plugin's columns to group by on that first show; empty: the list's grouping.
    pub group_by: &'a str,
    /// The view on that first show; `None`: the list's.
    pub view: Option<crate::View>,
    /// filemar may read the contents of the level's file entries ([`crate::ProvideReason::Stat`],
    /// [`crate::ProvideReason::Read`]).
    pub can_read: bool,
    /// filemar may write the level's entries and create entries by writing ([`crate::ProvideReason::Write`]).
    pub can_write: bool,
    /// Reads and writes may start at any offset; without it they run from an entry's start to its end.
    pub can_seek: bool,
}

/// What a path of the plugin's virtual file systems names ([`crate::Host::address`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Address {
    /// The id of the virtual folder.
    pub folder: String,
    /// A level's segments, or an entry's with its id last.
    pub segments: Vec<String>,
}

/// The ABI form of a description; holds the borrowed list, so it must outlive the [`FmLevel`].
pub(crate) struct RawLevel {
    _selected: Vec<FmStr>,
    pub level: FmLevel,
}

/// Borrows `level` as an [`FmLevel`].
pub(crate) fn raw_level(level: &LevelInfo) -> RawLevel {
    let selected: Vec<FmStr> = level.selected.iter().map(|s| FmStr::new(s)).collect();
    let raw = FmLevel {
        size: size_of::<FmLevel>(),
        title: FmStr::new(&level.title),
        address: FmStr::new(&level.address),
        status: FmStr::new(&level.status),
        profile: FmStr::new(&level.profile),
        // The vector moves into `RawLevel` unchanged, so its buffer stays where it is.
        selected: FmStrList::new(&selected),
    };
    RawLevel { _selected: selected, level: raw }
}

/// The ABI form of entries; holds the borrowed lists of cells, so it must outlive the [`FmEntry`]s.
pub(crate) struct RawEntries {
    _cells: Vec<Vec<FmStr>>,
    _chains: Vec<Vec<FmStr>>,
    pub entries: Vec<FmEntry>,
}

/// Borrows `entries` as [`FmEntry`]s.
pub(crate) fn raw_entries(entries: &[Entry]) -> RawEntries {
    let strs = |list: &[String]| -> Vec<FmStr> { list.iter().map(|c| FmStr::new(c)).collect() };
    let cells: Vec<Vec<FmStr>> = entries.iter().map(|e| strs(&e.cells)).collect();
    let chains: Vec<Vec<FmStr>> = entries.iter().map(|e| strs(&e.chain)).collect();
    let raw = entries
        .iter()
        .zip(cells.iter().zip(&chains))
        .map(|(e, (cells, chain))| {
            let has = |on: bool, flag: u32| if on { flag } else { 0 };
            FmEntry {
                size: size_of::<FmEntry>(),
                id: FmStr::new(&e.id),
                label: FmStr::new(&e.label),
                kind: e.kind as u32,
                flags: has(e.hidden, abi::ENTRY_HIDDEN)
                    | has(e.size.is_some(), abi::ENTRY_HAS_SIZE)
                    | has(e.modified.is_some(), abi::ENTRY_HAS_MODIFIED)
                    | has(e.created.is_some(), abi::ENTRY_HAS_CREATED)
                    | has(e.has_children, abi::ENTRY_HAS_CHILDREN),
                bytes: e.size.unwrap_or(0),
                modified: e.modified.unwrap_or(0),
                created: e.created.unwrap_or(0),
                real_path: FmStr::new(&e.real_path),
                icon: FmStr::new(&e.icon),
                // The vectors of cells and chains move into `RawEntries` unchanged, so their buffers stay.
                cells: FmStrList::new(cells),
                chain: FmStrList::new(chain),
            }
        })
        .collect();
    RawEntries { _cells: cells, _chains: chains, entries: raw }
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
            offset: 7,
            length: 9,
            bytes: b"abc".as_ptr(),
            byte_count: 3,
            flags: abi::WRITE_CREATE | abi::WRITE_FINISH,
        };
        // SAFETY: `raw` and its strings live for the test.
        let request = unsafe { ProvideRequest::from_raw(&raw) }.unwrap();
        assert_eq!(request.segments, ["..", "", "a/b"]);
        assert_eq!((request.reason, request.job, request.text), (Some(ProvideReason::Resolve), 42, "../x"));
        assert_eq!((request.offset, request.length, request.bytes), (7, 9, b"abc".as_slice()));
        let flags = request.write;
        assert_eq!((flags.create, flags.truncate, flags.finish, flags.discard), (true, false, true, false));
    }

    #[test]
    fn entries_reach_the_abi_with_their_flags_cells_and_chain() {
        let entry = Entry {
            id: "id/1".into(),
            label: "One".into(),
            kind: EntryKind::Folder,
            size: Some(5),
            created: Some(-3),
            cells: vec!["x".into(), "y".into()],
            chain: vec!["deep".into(), "er".into()],
            has_children: true,
            ..Entry::default()
        };
        let seen = with_raw(&Provided::Entries(vec![entry, Entry::file("two")]), |raw: &FmProvided| {
            // SAFETY: `raw` and what it points to live for this closure.
            unsafe {
                let list: Vec<FmEntry> = abi::elements(raw.entries, raw.entry_count).unwrap().collect();
                let first = list[0];
                assert_eq!((text(first.id), text(first.label), first.kind), ("id/1".into(), "One".into(), 1));
                assert_eq!(first.flags, abi::ENTRY_HAS_SIZE | abi::ENTRY_HAS_CREATED | abi::ENTRY_HAS_CHILDREN);
                assert_eq!((first.bytes, first.created, texts(first.cells)), (5, -3, vec!["x".into(), "y".into()]));
                assert_eq!(texts(first.chain), ["deep", "er"]);
                assert_eq!((list[1].flags, list[1].chain.len), (0, 0));
                raw.kind
            }
        });
        assert_eq!(seen, Some(abi::DATA_ENTRIES));
        let path = with_raw(&Provided::Path(vec!["a".into(), String::new()]), |raw| {
            // SAFETY: as above.
            (raw.kind, unsafe { texts(raw.segments) })
        });
        assert_eq!(path, Some((abi::DATA_PATH, vec!["a".into(), String::new()])));
        let message = Provided::Message { text: "Not connected".into(), command: "connect".into() };
        // SAFETY: as above.
        let message = with_raw(&message, |raw| unsafe { (raw.kind, text(raw.caption), text(raw.command)) });
        assert_eq!(message, Some((abi::DATA_MESSAGE, "Not connected".into(), "connect".into())));
        let bytes = with_raw(&Provided::Bytes { bytes: vec![1, 2, 3], end: true }, |raw| {
            // SAFETY: as above.
            (raw.kind, unsafe { std::slice::from_raw_parts(raw.bytes, raw.byte_count) }.to_vec(), raw.flags)
        });
        assert_eq!(bytes, Some((abi::DATA_BYTES, vec![1, 2, 3], abi::BYTES_END)));
    }

    #[test]
    fn a_description_reaches_the_abi_as_a_level() {
        let level = LevelInfo {
            title: "Level".into(),
            status: "3 rows".into(),
            profile: "table".into(),
            selected: vec!["::Vfs:p/f/a".into()],
            ..LevelInfo::default()
        };
        let seen = with_raw(&Provided::Level(level), |raw: &FmProvided| {
            // SAFETY: `raw` and what it points to live for this closure.
            unsafe {
                let l = *raw.level;
                (raw.kind, text(l.title), text(l.address), text(l.status), text(l.profile), texts(l.selected))
            }
        });
        let expected = (
            abi::DATA_LEVEL,
            "Level".into(),
            String::new(),
            "3 rows".into(),
            "table".into(),
            vec!["::Vfs:p/f/a".into()],
        );
        assert_eq!(seen, Some(expected));
    }
}
