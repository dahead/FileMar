//! Virtual file systems (API 0.9): a virtual folder with a scheme ([`super::FmVirtualFolder::scheme`]) lists
//! entries ([`FmEntry`]) on levels.
//!
//! A location in it is a chain of segments – each any string, the ids of the folder entries entered on the way –
//! that filemar keeps in its own path string (history, tabs, session): build it with
//! [`super::FmHostApi::entries_path`] and read it with [`super::FmHostApi::entries_address`], never parse it. The
//! address of an entry is the path of its level, its [`FmEntry::chain`] and its id as the last segment – the same
//! string as the path of the level that entering a folder entry shows. Selections, invocations, events and every
//! call that takes a path name entries this way.
//!
//! Every request for such a folder is a job ([`super::FmProvideRequest::job`]): the plugin answers at once or
//! [`DATA_PENDING`] and then [`super::FmHostApi::job_answer`] from any thread, reports progress with
//! [`super::FmHostApi::job_progress`] and hears [`super::EVENT_JOB_CANCELLED`] when nobody waits any more. Each
//! request has one topic and one kind of answer:
//!
//! - the entries of a level ([`super::PROVIDE_FIRST`], [`super::PROVIDE_REFRESH`]): [`DATA_ENTRIES`] in batches, a
//!   message ([`DATA_MESSAGE`]) or an error;
//! - the description of a chain ([`PROVIDE_LEVEL`]): [`DATA_LEVEL`] ([`FmLevel`]: title, address bar text, status
//!   text, profile, entries to select), asked once per visit and changed later with
//!   [`super::FmHostApi::level_changed`];
//! - the chain a typed address names ([`PROVIDE_RESOLVE`]): [`DATA_PATH`].
//!
//! What a level offers is its profile ([`FmProfile`], [`super::FmHostApi::register_profile`]): the shown columns,
//! the sort, grouping and view of its first show and what filemar may ask of its entries (`CAN_*`). A level names its profile in its description; without one
//! the folder's ([`super::FmVirtualFolder::profile`]) applies.

use super::{FmStr, FmStrList};
use std::ffi::c_void;

/// [`super::FmVirtualFolder::flags`] (API 0.9): filemar keeps the levels a list visited in its cache and shows them
/// again without asking the plugin (Refresh asks). The plugin keeps them up to date with
/// [`super::FmHostApi::entries_changed`]; [`EVENT_FOLDER_RELEASED`] says when filemar no longer holds one.
pub const VIRTUAL_CACHE: u32 = 1 << 2;

/// [`super::FmProvideRequest::reason`] (API 0.9): the user typed `text` into the address bar while a level of the
/// folder is shown (`segments`: that level, the base of relative input), or typed an address with the folder's
/// scheme (`segments` empty). The plugin answers [`DATA_PATH`] with the chain it names, [`DATA_ERROR`], or
/// [`DATA_PENDING`] and later [`super::FmHostApi::job_answer`].
pub const PROVIDE_RESOLVE: u32 = 4;
/// [`super::FmProvideRequest::reason`] (API 0.9): the description of the chain `segments` – a level when a list
/// visits it (once per visit, not on a refresh), or an entry whose address text filemar needs (Copy path). The
/// plugin answers [`DATA_LEVEL`], nothing ([`super::DATA_NONE`]: every field at its default), [`super::DATA_ERROR`],
/// or [`DATA_PENDING`] and later [`super::FmHostApi::job_answer`].
pub const PROVIDE_LEVEL: u32 = 5;

/// [`super::FmProvided::kind`] (API 0.9): entries of a level, and nothing else: `entries`. A level's batches
/// together are its entries.
pub const DATA_ENTRIES: u32 = 8;
/// The answer comes later (API 0.9) through [`super::FmHostApi::job_answer`] with the request's `job`.
pub const DATA_PENDING: u32 = 9;
/// The chain an address names ([`PROVIDE_RESOLVE`], API 0.9): `segments`.
pub const DATA_PATH: u32 = 10;
/// A message instead of entries (API 0.9): `caption` (e.g. "Not connected"), shown in the empty list; `command`:
/// the id of one of the plugin's commands, shown as a button below it (empty: none).
pub const DATA_MESSAGE: u32 = 11;
/// The description of a chain ([`PROVIDE_LEVEL`], API 0.9): `level` ([`FmLevel`]).
pub const DATA_LEVEL: u32 = 12;

/// [`FmEntry::kind`]: a file (opening it does nothing yet).
pub const ENTRY_FILE: u32 = 0;
/// A folder: entering it appends its id to the chain and asks the plugin for that level.
pub const ENTRY_FOLDER: u32 = 1;
/// A link (shown with the link arrow).
pub const ENTRY_LINK: u32 = 2;
/// Anything else.
pub const ENTRY_OTHER: u32 = 3;

/// [`FmEntry::flags`]: hidden (shown only with "Hidden items").
pub const ENTRY_HIDDEN: u32 = 1 << 0;
/// `bytes` holds the size; without it the Size cell stays empty (and sorts last).
pub const ENTRY_HAS_SIZE: u32 = 1 << 1;
/// `modified` holds the time of the last change.
pub const ENTRY_HAS_MODIFIED: u32 = 1 << 2;
/// `created` holds the time of creation.
pub const ENTRY_HAS_CREATED: u32 = 1 << 3;
/// The entry has children the navigation pane's tree can show.
pub const ENTRY_HAS_CHILDREN: u32 = 1 << 4;
/// All entry flags this API version knows.
pub const ENTRY_ALL: u32 = ENTRY_HIDDEN | ENTRY_HAS_SIZE | ENTRY_HAS_MODIFIED | ENTRY_HAS_CREATED | ENTRY_HAS_CHILDREN;

/// Most entries of one level (all batches of a read together).
pub const ENTRIES_MAX: usize = 1_000_000;

/// The built-in columns a profile can list in [`FmProfile::columns`]; the plugin's own columns are listed as
/// [`super::COLUMN_PLUGIN_PREFIX`] and their id. `"type"` shows filemar's type name by the label's extension;
/// `"folder"` where an entry lies: its [`FmEntry::chain`] joined by the folder's separator, for an entry with a
/// real path and no chain the folder of that path.
pub const ENTRY_COLUMNS: [&str; 6] = ["name", "size", "modified", "created", "type", "folder"];

/// Most segments of a chain.
pub const CHAIN_MAX: usize = 4096;
/// Most columns of a profile, and most cells of an entry.
pub const PROFILE_COLUMNS_MAX: usize = 64;

/// One entry of a level.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmEntry {
    pub size: usize,
    /// Unique in its level together with `chain`: the last segment of its address, the key for
    /// [`super::FmHostApi::entries_changed`]. Keep it stable across restarts (history and sessions store the
    /// chains). Any string, also empty, `.` or `/`.
    pub id: FmStr,
    /// The name shown; sorting, filtering and type-ahead use it. Empty: the id.
    pub label: FmStr,
    /// `ENTRY_FILE`, `ENTRY_FOLDER`, `ENTRY_LINK` or `ENTRY_OTHER`.
    pub kind: u32,
    /// `ENTRY_*` flags.
    pub flags: u32,
    /// The size in bytes ([`ENTRY_HAS_SIZE`]).
    pub bytes: u64,
    /// Seconds since the Unix epoch ([`ENTRY_HAS_MODIFIED`], [`ENTRY_HAS_CREATED`]).
    pub modified: i64,
    pub created: i64,
    /// The full path of a real file or folder the entry stands for; empty: none. Opening, copying and Properties
    /// act on it; filemar reads its size and times from the disk unless the entry has any of them; a folder entry
    /// with a real path leads into the real folder.
    pub real_path: FmStr,
    /// Id of a registered icon; empty: by the label's extension, a folder icon for folders.
    pub icon: FmStr,
    /// The texts of the plugin's own columns that the level's profile lists, in that order (missing ones are
    /// empty).
    pub cells: FmStrList,
    /// The segments between the asked level and the entry, for an entry that lies deeper (a search match, a
    /// flattened list); empty: it lies in the level. Its address is the level, this chain and its id.
    pub chain: FmStrList,
}

/// The description of a chain ([`DATA_LEVEL`], [`super::FmHostApi::level_changed`]).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmLevel {
    pub size: usize,
    /// Its name in tabs, the window title and its breadcrumb; empty: its last segment, else the folder's title.
    pub title: FmStr,
    /// The address bar's text; empty: the scheme, `://` and the segments joined by the folder's separator.
    pub address: FmStr,
    /// The status bar text while the level is shown; may be empty.
    pub status: FmStr,
    /// Id of a registered profile ([`FmProfile`]); empty: the folder's.
    pub profile: FmStr,
    /// Addresses of entries ([`super::FmHostApi::entries_path`]) to select, replacing the selection; empty: the
    /// selection stays.
    pub selected: FmStrList,
}

/// What a level offers ([`super::FmHostApi::register_profile`]). Later versions add fields.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmProfile {
    pub size: usize,
    pub id: FmStr,
    /// The shown columns in their order: [`ENTRY_COLUMNS`] and `plugin:<id>` for the plugin's own (registered
    /// before); only these are shown. At most [`PROFILE_COLUMNS_MAX`].
    pub columns: FmStrList,
    /// The sort column when a list shows a level with this profile for the first time (one of `columns`); empty:
    /// the list's sort stays.
    pub sort: FmStr,
    /// `SORT_*` for `sort`.
    pub sort_order: u32,
    /// The grouping on that first show: the id of one of the plugin's columns with `COLUMN_GROUP` (without the
    /// `plugin:` prefix); empty: the list's grouping stays.
    pub group_by: FmStr,
    /// The view on that first show: `VIEW_*`; `VIEW_DEFAULT`: the list's view stays.
    pub view: u32,
    /// What filemar may ask of the level's entries: `CAN_*` flags ([`super::stream`]); 0: the level is read-only
    /// and the contents of its entries stay with the plugin.
    pub capabilities: u32,
}

/// What a path of the plugin's virtual file systems names ([`super::FmHostApi::entries_address`]).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmAddress {
    pub size: usize,
    /// The id of the virtual folder.
    pub folder: FmStr,
    /// The chain: a level's segments, or an entry's with its id last.
    pub segments: FmStrList,
}

/// [`super::FmHostApi::entries_address`]: receives the address, borrowed for the call.
pub type FmAddressSink = unsafe extern "C" fn(user: *mut c_void, address: *const FmAddress);

/// [`super::FmHostApi::get_held_folders`]: receives the paths, borrowed for the call.
pub type FmStrListSink = unsafe extern "C" fn(user: *mut c_void, paths: FmStrList);
