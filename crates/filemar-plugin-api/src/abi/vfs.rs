//! Virtual file systems (API 0.9): a virtual folder with a scheme ([`super::FmVirtualFolder::scheme`]) lists
//! entries ([`FmEntry`]) on levels.
//!
//! A location in it is a chain of segments – each any string, the ids of the folder entries entered on the way –
//! that filemar keeps in its own path string (history, tabs, session): build it with
//! [`super::FmHostApi::entries_path`], never parse it. filemar asks for a level with
//! [`super::FmPluginApi::provide`] (`PROVIDER_FOLDER`, [`super::FmProvideRequest::segments`]); the plugin answers
//! its entries at once ([`DATA_ENTRIES`]), a message ([`DATA_MESSAGE`]) or an error, or [`DATA_PENDING`] and then
//! hands the entries over from any thread in batches ([`super::FmHostApi::set_entries`] with the request's
//! [`super::FmProvideRequest::job`]). Text typed into the address bar goes to the plugin ([`PROVIDE_RESOLVE`]),
//! which answers the chain it names ([`DATA_PATH`]).

use super::{FmStr, FmStrList};
use std::ffi::c_void;

/// [`super::FmVirtualFolder::flags`] (API 0.9): filemar keeps the levels a list visited in its cache and shows them
/// again without asking the plugin (Refresh asks). The plugin keeps them up to date with
/// [`super::FmHostApi::entries_changed`]; [`EVENT_FOLDER_RELEASED`] says when filemar no longer holds one.
pub const VIRTUAL_CACHE: u32 = 1 << 2;

/// [`super::FmProvideRequest::reason`] (API 0.9): the user typed `text` into the address bar while a level of the
/// folder is shown (`segments`: that level, the base of relative input), or typed an address with the folder's
/// scheme (`segments` empty). The plugin answers [`DATA_PATH`] with the chain it names, [`DATA_ERROR`], or
/// [`DATA_PENDING`] and later [`super::FmHostApi::resolved`].
pub const PROVIDE_RESOLVE: u32 = 4;

/// [`super::FmProvided::kind`] (API 0.9): the entries of a level: `entries`, `caption` (the status bar text),
/// `selected` (ids to select once shown), `address` (the address bar's text; empty: the scheme, `://` and the
/// segments joined by the folder's separator), `title` (the level's name in tabs, the window title and its
/// breadcrumb; empty: its last segment, else the folder's title) and `columns`.
pub const DATA_ENTRIES: u32 = 8;
/// The answer comes later (API 0.9): entries through [`super::FmHostApi::set_entries`], a resolved address through
/// [`super::FmHostApi::resolved`], both with the request's `job`.
pub const DATA_PENDING: u32 = 9;
/// The chain an address names ([`PROVIDE_RESOLVE`], API 0.9): `segments`.
pub const DATA_PATH: u32 = 10;
/// A message instead of entries (API 0.9): `caption` (e.g. "Not connected"), shown in the empty list; `command`:
/// the id of one of the plugin's commands, shown as a button below it (empty: none).
pub const DATA_MESSAGE: u32 = 11;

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
/// All entry flags this API version knows.
pub const ENTRY_ALL: u32 = ENTRY_HIDDEN | ENTRY_HAS_SIZE | ENTRY_HAS_MODIFIED | ENTRY_HAS_CREATED;

/// Most entries of one level (all batches of a read together).
pub const ENTRIES_MAX: usize = 1_000_000;

/// The built-in columns an answer can list in [`super::FmProvided::columns`]; the plugin's own columns are listed
/// as [`super::COLUMN_PLUGIN_PREFIX`] and their id. Only the listed columns are shown, in their order.
pub const ENTRY_COLUMNS: [&str; 5] = ["name", "size", "modified", "created", "type"];

/// One entry of a level.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmEntry {
    pub size: usize,
    /// Unique in its level: its segment when it is entered, the key for the selection, for
    /// [`super::FmHostApi::entries_changed`] and later edits. Keep it stable across restarts (history and sessions
    /// store the chains). Any string, also empty, `.` or `/`.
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
    /// The text of the Type column; empty: filemar's by the extension.
    pub type_name: FmStr,
    /// Shown on hover; may be empty.
    pub tooltip: FmStr,
    /// The texts of the plugin's own columns that the answer lists, in that order (missing ones are empty).
    pub cells: FmStrList,
}

/// [`super::FmHostApi::get_held_folders`]: receives the paths, borrowed for the call.
pub type FmStrListSink = unsafe extern "C" fn(user: *mut c_void, paths: FmStrList);
