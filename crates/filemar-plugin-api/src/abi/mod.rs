//! The C ABI between filemar's plugin host and a plugin library (`.dll` / `.so`).
//!
//! Everything here is `#[repr(C)]` and stable within one API major version; any language with a C ABI can implement
//! a plugin from these definitions. Rust plugins use the safe SDK of this crate instead ([`crate::Plugin`],
//! [`crate::export_plugin!`]).
//!
//! # Loading
//!
//! A plugin library exports two functions:
//! - [`VERSION_SYMBOL`] (`u32 filemar_plugin_api_version(void)`): the API version it was built against,
//!   `major << 16 | minor` ([`API_VERSION`]). The host refuses a different major or a newer minor.
//! - [`INIT_SYMBOL`] (`const FmPluginApi *filemar_plugin_init(const FmHostApi *host)`): called once on the plugin's
//!   thread. The plugin registers its contributions through `host` and returns its own function table, or null if it
//!   cannot start (it should log why first).
//!
//! # Rules
//!
//! - Strings are [`FmStr`]: UTF-8, not NUL-terminated, borrowed for the duration of the call only (copy what you
//!   keep). Strings the host returns ([`FmHostApi::storage_dir`], [`FmHostApi::language`]) live until `shutdown`.
//! - Every struct passed by pointer starts with `size`: the `size_of` the caller was built with. Later minor versions
//!   only append fields; the receiver reads fields within `size` and treats missing ones as empty / zero.
//! - The host calls a plugin's functions ([`FmPluginApi`]) from one thread at a time, never concurrently, and never
//!   after `shutdown`. A plugin may call the [`FmHostApi`] functions from any thread until `shutdown` returns.
//! - Calls must return quickly (the host gives up on a call after a few seconds and disables the plugin): run long
//!   work on your own threads.
//! - Never unwind (C++ exceptions, Rust panics) across these functions: the host process would abort.
//! - Ids (commands, menu items, columns, marks, icons) are local to the plugin and share one id space: ASCII letters,
//!   digits, `_`, `-` and `.`, at most 64 bytes.
//!
//! # Versions
//!
//! 0.1: commands, context menu entries, log, storage folder, language.
//! 0.2 ([`view`]): status messages, folder events, list columns, item marks with folder data, icons for drives,
//! context menu entries for drive kinds ([`FmMenuItem::drive_kinds`]).

mod view;

pub use view::*;

use std::ffi::c_void;
use std::str::Utf8Error;

/// Major API version: changes break plugins built for another major.
pub const API_MAJOR: u16 = 0;
/// Minor API version: additions only. While the major is 0 the API is unstable and any change may break plugins.
pub const API_MINOR: u16 = 2;
/// [`API_MAJOR`] and [`API_MINOR`] packed as `major << 16 | minor`.
pub const API_VERSION: u32 = pack_version(API_MAJOR, API_MINOR);

/// Name of the exported init function, NUL-terminated.
pub const INIT_SYMBOL: &[u8] = b"filemar_plugin_init\0";
/// Name of the exported API version function, NUL-terminated.
pub const VERSION_SYMBOL: &[u8] = b"filemar_plugin_api_version\0";

/// Signature of [`INIT_SYMBOL`].
pub type InitFn = unsafe extern "C" fn(host: *const FmHostApi) -> *const FmPluginApi;
/// Signature of [`VERSION_SYMBOL`].
pub type VersionFn = unsafe extern "C" fn() -> u32;

/// Packs a version as `major << 16 | minor`.
pub const fn pack_version(major: u16, minor: u16) -> u32 {
    (major as u32) << 16 | minor as u32
}

/// Splits a packed version into `(major, minor)`.
pub const fn unpack_version(version: u32) -> (u16, u16) {
    ((version >> 16) as u16, version as u16)
}

/// A borrowed UTF-8 string: pointer and length in bytes, not NUL-terminated. `ptr` may be null when `len` is 0.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmStr {
    pub ptr: *const u8,
    pub len: usize,
}

impl FmStr {
    /// The empty string.
    pub const EMPTY: FmStr = FmStr { ptr: std::ptr::null(), len: 0 };

    /// Borrows `s`; the result is valid as long as `s` is.
    pub const fn new(s: &str) -> FmStr {
        FmStr { ptr: s.as_ptr(), len: s.len() }
    }

    /// The string, checked for UTF-8.
    ///
    /// # Safety
    /// `ptr` must point to `len` readable bytes that stay valid and unchanged for `'a` (or `len` must be 0).
    pub unsafe fn as_str<'a>(self) -> Result<&'a str, Utf8Error> {
        if self.len == 0 || self.ptr.is_null() {
            return Ok("");
        }
        // SAFETY: the caller guarantees `len` readable bytes at `ptr` for `'a`.
        std::str::from_utf8(unsafe { std::slice::from_raw_parts(self.ptr, self.len) })
    }
}

/// A borrowed list of strings. `items` may be null when `len` is 0.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmStrList {
    pub items: *const FmStr,
    pub len: usize,
}

impl FmStrList {
    /// The empty list.
    pub const EMPTY: FmStrList = FmStrList { items: std::ptr::null(), len: 0 };

    /// Borrows `items`; the result is valid as long as `items` (and the strings they point to) are.
    pub const fn new(items: &[FmStr]) -> FmStrList {
        FmStrList { items: items.as_ptr(), len: items.len() }
    }

    /// The items.
    ///
    /// # Safety
    /// `items` must point to `len` initialized [`FmStr`]s that stay valid for `'a` (or `len` must be 0).
    pub unsafe fn as_slice<'a>(self) -> &'a [FmStr] {
        if self.len == 0 || self.items.is_null() {
            return &[];
        }
        // SAFETY: the caller guarantees `len` initialized items at `items` for `'a`.
        unsafe { std::slice::from_raw_parts(self.items, self.len) }
    }
}

/// Result of a call. Unknown values mean failure.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FmStatus(pub i32);

impl FmStatus {
    pub const OK: FmStatus = FmStatus(0);
    /// A pointer was null, a string not UTF-8, an id malformed or a `size` too small.
    pub const INVALID_ARGUMENT: FmStatus = FmStatus(1);
    /// The id is already registered by this plugin.
    pub const DUPLICATE_ID: FmStatus = FmStatus(2);
    /// No contribution with this id.
    pub const NOT_FOUND: FmStatus = FmStatus(3);
    /// The host does not support this (e.g. an unknown flag).
    pub const UNSUPPORTED: FmStatus = FmStatus(4);
    /// Anything else; the plugin or the host logged the reason.
    pub const FAILED: FmStatus = FmStatus(5);
}

/// Log levels for [`FmHostApi::log`].
pub const LOG_ERROR: u32 = 1;
pub const LOG_WARN: u32 = 2;
pub const LOG_INFO: u32 = 3;
pub const LOG_DEBUG: u32 = 4;

/// [`FmMenuItem::targets`]: the context menu of selected files.
pub const MENU_FILES: u32 = 1 << 0;
/// [`FmMenuItem::targets`]: the context menu of selected folders.
pub const MENU_FOLDERS: u32 = 1 << 1;
/// [`FmMenuItem::targets`]: the context menu of the folder background (nothing selected).
pub const MENU_BACKGROUND: u32 = 1 << 2;
/// [`FmMenuItem::targets`]: the context menu of drives (sidebar, This PC).
pub const MENU_DRIVES: u32 = 1 << 3;
/// [`FmMenuItem::targets`]: the context menu of other navigation pane entries.
pub const MENU_SIDEBAR: u32 = 1 << 4;
/// All targets this API version knows.
pub const MENU_ALL: u32 = MENU_FILES | MENU_FOLDERS | MENU_BACKGROUND | MENU_DRIVES | MENU_SIDEBAR;

/// A command: shows up in the command palette, can get a shortcut and is what buttons and menu entries run.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCommand {
    pub size: usize,
    pub id: FmStr,
    /// Shown in menus and the command palette, in filemar's language ([`FmHostApi::language`]).
    pub title: FmStr,
    /// Longer text for tooltips; may be empty.
    pub description: FmStr,
    /// Default shortcut in GPUI's keystroke notation (`"ctrl-shift-t"`); empty for none. The user can change it.
    pub shortcut: FmStr,
}

/// A context menu entry that runs one of the plugin's commands (its title is the command's title).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmMenuItem {
    pub size: usize,
    pub id: FmStr,
    /// Id of a command this plugin registered.
    pub command: FmStr,
    /// Where it appears: `MENU_*` flags.
    pub targets: u32,
    /// For [`MENU_FILES`]: only when every selected file has one of these extensions (without the dot, compared
    /// case-insensitively). Empty: all files.
    pub extensions: FmStrList,
    /// Since 0.2. For [`MENU_DRIVES`]: only for drives of these kinds (`DRIVE_*` flags). 0: every drive.
    pub drive_kinds: u32,
}

/// What a command was run on.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmInvocation {
    pub size: usize,
    /// Id of the plugin's command.
    pub command: FmStr,
    /// Folder of the list the command was run in (a path, or a virtual folder such as `trash:`); may be empty.
    pub folder: FmStr,
    /// Full paths of the selected items (or the drive / sidebar entry of the context menu).
    pub selection: FmStrList,
    /// Full path of the focused item; empty if none.
    pub focused: FmStr,
}

/// What the host offers a plugin. Valid from `init` until `shutdown` returns; all functions are thread-safe.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmHostApi {
    pub size: usize,
    /// API version of the host; a plugin built for a newer minor must check `size` before using later fields.
    pub api_major: u16,
    pub api_minor: u16,
    /// Opaque; the first argument of every function below.
    pub host: *mut c_void,
    /// Writes to the plugin's log (shown in Settings → Plugins).
    pub log: unsafe extern "C" fn(host: *mut c_void, level: u32, message: FmStr),
    /// Registers a command; a second registration of the same id fails with `DUPLICATE_ID`.
    pub register_command: unsafe extern "C" fn(host: *mut c_void, command: *const FmCommand) -> FmStatus,
    pub register_menu_item: unsafe extern "C" fn(host: *mut c_void, item: *const FmMenuItem) -> FmStatus,
    /// Removes a contribution of any kind by id (a command also removes the menu items that run it).
    pub unregister: unsafe extern "C" fn(host: *mut c_void, id: FmStr) -> FmStatus,
    /// The plugin's own folder for data and settings (exists; kept across updates, deleted with the plugin).
    pub storage_dir: unsafe extern "C" fn(host: *mut c_void) -> FmStr,
    /// filemar's UI language as a BCP 47 tag (today the primary language only: `"en"`, `"de"`).
    pub language: unsafe extern "C" fn(host: *mut c_void) -> FmStr,
    // ---- 0.2 ----
    /// Shows a short message in the status bar of the window the user works in (`LOG_ERROR`: as an error). Use it
    /// for the result of a command; the text is in filemar's language.
    pub show_status: unsafe extern "C" fn(host: *mut c_void, level: u32, text: FmStr),
    /// Sets the events the plugin gets through [`FmPluginApi::event`] (`EVENT_*` flags; 0: none). Replaces the
    /// previous set.
    pub subscribe: unsafe extern "C" fn(host: *mut c_void, events: u32) -> FmStatus,
    /// Registers a column of the details view; see [`FmColumn`].
    pub register_column: unsafe extern "C" fn(host: *mut c_void, column: *const FmColumn) -> FmStatus,
    /// Registers a mark that folder data assigns to items; see [`FmMark`].
    pub register_mark: unsafe extern "C" fn(host: *mut c_void, mark: *const FmMark) -> FmStatus,
    /// Registers an icon; see [`FmIcon`].
    pub register_icon: unsafe extern "C" fn(host: *mut c_void, icon: *const FmIcon) -> FmStatus,
    /// Sets the plugin's data for one folder (marks of its items, status bar text), replacing what it set for that
    /// folder before. Callable at any time from any thread; filemar caches it and paints from the cache.
    pub set_folder_data: unsafe extern "C" fn(host: *mut c_void, data: *const FmFolderData) -> FmStatus,
    /// Removes the plugin's data of `folder` (empty: of every folder).
    pub clear_folder_data: unsafe extern "C" fn(host: *mut c_void, folder: FmStr) -> FmStatus,
}

/// What a plugin offers the host; returned by `init`, valid until `shutdown` returns.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmPluginApi {
    pub size: usize,
    /// Opaque; the first argument of every function below.
    pub plugin: *mut c_void,
    /// Runs one of the plugin's commands.
    pub invoke: unsafe extern "C" fn(plugin: *mut c_void, invocation: *const FmInvocation) -> FmStatus,
    /// Last call: stop the plugin's threads and free everything. The table is invalid afterwards.
    pub shutdown: unsafe extern "C" fn(plugin: *mut c_void),
    // ---- 0.2 ----
    /// An event the plugin subscribed to ([`FmHostApi::subscribe`]); may be null. Must return quickly.
    pub event: Option<unsafe extern "C" fn(plugin: *mut c_void, event: *const FmEvent)>,
}

/// Size of an [`FmMenuItem`] of API 0.1 (before [`FmMenuItem::drive_kinds`]).
pub const MENU_ITEM_SIZE_0_1: usize = std::mem::offset_of!(FmMenuItem, drive_kinds);
/// Size of an [`FmPluginApi`] of API 0.1 (before [`FmPluginApi::event`]).
pub const PLUGIN_API_SIZE_0_1: usize = std::mem::offset_of!(FmPluginApi, event);
