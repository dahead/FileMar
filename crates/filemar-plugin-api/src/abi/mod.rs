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
//! - Every struct passed by pointer starts with `size`: the `size_of` the caller was built with. Array elements
//!   ([`FmItem`], [`FmDocLine`], …) have no `size`; their layout is fixed within an API version.
//! - The host calls a plugin's functions ([`FmPluginApi`]) from one thread at a time, never concurrently, and never
//!   after `shutdown`. A plugin may call the [`FmHostApi`] functions from any thread until `shutdown` returns.
//! - Calls must return quickly (the host gives up on a call after a few seconds and disables the plugin): run long
//!   work on your own threads and show it with `progress_start` / `progress_update` / `progress_end`.
//! - Queries that filemar answers (`get_list`, `get_windows`, `get_clipboard`) block the calling thread until the
//!   answer is there (at most [`QUERY_TIMEOUT_MS`]); the data is handed to a sink callback and borrowed for that
//!   callback only.
//! - Dialogs, file operations and progress run asynchronously: their functions return an id at once and the result
//!   comes later as an event (`EVENT_DIALOG`, `EVENT_OPERATION`, `EVENT_PROGRESS`), without subscribing.
//! - Never unwind (C++ exceptions, Rust panics) across these functions: the host process would abort.
//! - Ids of contributions (commands, menu items, columns, marks, icons, buttons, toolbars, status items, providers,
//!   settings, navigation pane sections, virtual folders) are local to the plugin and share one id space: ASCII letters, digits, `_`, `-` and `.`, at most 64
//!   bytes.
//! - Texts a plugin registers (titles, labels, descriptions) are translated by the host when the plugin ships a
//!   translation for filemar's language (`i18n/<language>.toml` next to its library: `"English" = "Deutsch"`).
//!
//! # Versions
//!
//! While the major version is 0 the API is unstable: the host loads only plugins built for exactly its version.
//!
//! - 0.1: commands, context menu entries, log, storage folder, language.
//! - 0.2 ([`view`]): status messages, folder events, list columns, item marks with folder data, icons for drives,
//!   context menu entries for drive kinds.
//! - 0.3: buttons and toolbars, menu bar entries, status bar items ([`ui`]); icons and overlays of items
//!   ([`FmMark`]); icon, thumbnail, preview and properties providers ([`provide`]); settings and dialogs
//!   ([`ui`]); information about lists, windows, the theme and the clipboard ([`info`]); actions – navigate,
//!   select, refresh, open, clipboard, file operations, notifications, progress ([`actions`]); events for the
//!   selection, tabs, theme, language, start and exit ([`events`]); translations; the filemar version.
//! - 0.4: sorting, grouping and quick filters by a plugin's column ([`FmColumn::flags`]) and several marks per item
//!   ([`FmFolderData`]); navigation pane sections and entries, virtual folders ([`places`]); context menu entries
//!   for the plugin's own navigation pane entries ([`MENU_OWN_ENTRIES`]); the plugin's id.

mod actions;
mod events;
mod info;
mod places;
mod provide;
mod ui;
mod view;

pub use actions::*;
pub use events::*;
pub use info::*;
pub use places::*;
pub use provide::*;
pub use ui::*;
pub use view::*;

use std::ffi::c_void;
use std::str::Utf8Error;

/// Major API version: changes break plugins built for another major.
pub const API_MAJOR: u16 = 0;
/// Minor API version. While the major is 0 every minor version is incompatible with the others.
pub const API_MINOR: u16 = 4;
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
/// [`FmMenuItem::targets`]: the context menu of the plugin's own navigation pane entries ([`FmSidebarEntry`]).
pub const MENU_OWN_ENTRIES: u32 = 1 << 5;
/// All targets this API version knows.
pub const MENU_ALL: u32 = MENU_FILES | MENU_FOLDERS | MENU_BACKGROUND | MENU_DRIVES | MENU_SIDEBAR | MENU_OWN_ENTRIES;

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
    /// For [`MENU_DRIVES`]: only for drives of these kinds (`DRIVE_*` flags). 0: every drive.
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
    /// API version of the host.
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
    /// filemar's version (`"1.4.0"`).
    pub app_version: unsafe extern "C" fn(host: *mut c_void) -> FmStr,
    /// `text` in filemar's language from the plugin's translations (`i18n/<language>.toml`); `text` itself when there
    /// is none. The result lives until `shutdown`.
    pub translate: unsafe extern "C" fn(host: *mut c_void, text: FmStr) -> FmStr,
    // ---- UI ([`ui`]) ----
    /// A button that runs a command, in the command bar or in one of the plugin's toolbars; see [`FmButton`].
    pub register_button: unsafe extern "C" fn(host: *mut c_void, button: *const FmButton) -> FmStatus,
    /// A toolbar of the plugin's own, shown below the command bar; see [`FmToolbar`].
    pub register_toolbar: unsafe extern "C" fn(host: *mut c_void, toolbar: *const FmToolbar) -> FmStatus,
    /// An entry in one of the menu bar's menus; see [`FmMenuBarItem`].
    pub register_menu_bar_item: unsafe extern "C" fn(host: *mut c_void, item: *const FmMenuBarItem) -> FmStatus,
    /// An item in the status bar of every window; see [`FmStatusItem`].
    pub register_status_item: unsafe extern "C" fn(host: *mut c_void, item: *const FmStatusItem) -> FmStatus,
    /// Changes a status bar item's text and tooltip.
    pub set_status_item: unsafe extern "C" fn(host: *mut c_void, id: FmStr, text: FmStr, tooltip: FmStr) -> FmStatus,
    /// A provider of icons, thumbnails, previews or properties for some file types; see [`FmProvider`].
    pub register_provider: unsafe extern "C" fn(host: *mut c_void, provider: *const FmProvider) -> FmStatus,
    /// A setting shown on the plugin's settings page; see [`FmSetting`].
    pub register_setting: unsafe extern "C" fn(host: *mut c_void, setting: *const FmSetting) -> FmStatus,
    /// The value of one of the plugin's settings (its default until the user changes it), handed to `sink`.
    pub get_setting: unsafe extern "C" fn(host: *mut c_void, id: FmStr, user: *mut c_void, sink: FmStrSink) -> FmStatus,
    /// Changes one of the plugin's settings (filemar stores it; no `EVENT_SETTING` follows for the plugin's own
    /// change).
    pub set_setting: unsafe extern "C" fn(host: *mut c_void, id: FmStr, value: FmStr) -> FmStatus,
    /// Shows a dialog in the window the user works in; returns its id (0: failed). The answer comes as an
    /// `EVENT_DIALOG` event with that id.
    pub show_dialog: unsafe extern "C" fn(host: *mut c_void, dialog: *const FmDialog) -> u64,
    // ---- Information ([`info`]) ----
    /// The state of a list (`LIST_*`) of the window the user works in, handed to `sink`. Blocks until filemar
    /// answered.
    pub get_list: unsafe extern "C" fn(host: *mut c_void, which: u32, user: *mut c_void, sink: FmListSink) -> FmStatus,
    /// filemar's windows with their tabs, handed to `sink`. Blocks until filemar answered.
    pub get_windows: unsafe extern "C" fn(host: *mut c_void, user: *mut c_void, sink: FmWindowsSink) -> FmStatus,
    /// The colors of filemar's theme; fills `theme` up to its `size`. Does not block.
    pub get_theme: unsafe extern "C" fn(host: *mut c_void, theme: *mut FmTheme) -> FmStatus,
    /// The clipboard's text and files, handed to `sink`. Blocks until filemar answered.
    pub get_clipboard: unsafe extern "C" fn(host: *mut c_void, user: *mut c_void, sink: FmClipboardSink) -> FmStatus,
    // ---- Actions ([`actions`]) ----
    /// Puts text and / or files on the clipboard (files: for paste in a file manager, `cut` to move them).
    pub set_clipboard: unsafe extern "C" fn(host: *mut c_void, clipboard: *const FmClipboard) -> FmStatus,
    /// Shows a folder; see [`FmNavigate`].
    pub navigate: unsafe extern "C" fn(host: *mut c_void, navigate: *const FmNavigate) -> FmStatus,
    /// Selects items of a list; see [`FmSelect`].
    pub select: unsafe extern "C" fn(host: *mut c_void, select: *const FmSelect) -> FmStatus,
    /// Reads the lists showing `folder` again (empty: the active list of the window the user works in). A virtual
    /// folder of the plugin without an argument refreshes it with every argument.
    pub refresh: unsafe extern "C" fn(host: *mut c_void, folder: FmStr) -> FmStatus,
    /// Opens a file with its default application, or shows a folder in the active list.
    pub open: unsafe extern "C" fn(host: *mut c_void, path: FmStr) -> FmStatus,
    /// Runs a file operation with filemar's engine (progress, conflicts, undo); returns its id (0: refused). The
    /// result comes as an `EVENT_OPERATION` event with that id. See [`FmFileOperation`].
    pub file_operation: unsafe extern "C" fn(host: *mut c_void, operation: *const FmFileOperation) -> u64,
    /// Shows a notification in the window the user works in (`LOG_*` level: error, warning, information).
    pub notify: unsafe extern "C" fn(host: *mut c_void, level: u32, title: FmStr, text: FmStr),
    /// Shows a progress card for long work; returns its id. With [`PROGRESS_CANCELLABLE`] it has a Cancel button:
    /// a click sends `EVENT_PROGRESS` and makes `progress_cancelled` true.
    pub progress_start: unsafe extern "C" fn(host: *mut c_void, title: FmStr, flags: u32) -> u64,
    /// Moves the progress (`fraction` 0..=1; below 0: unknown) and sets its text (empty: unchanged).
    pub progress_update: unsafe extern "C" fn(host: *mut c_void, id: u64, fraction: f32, text: FmStr),
    /// Removes the progress card.
    pub progress_end: unsafe extern "C" fn(host: *mut c_void, id: u64),
    /// 1 when the user cancelled the progress, else 0. Does not block: poll it in a loop.
    pub progress_cancelled: unsafe extern "C" fn(host: *mut c_void, id: u64) -> u32,
    // ---- Places ([`places`], API 0.4) ----
    /// The plugin's id (from its manifest), e.g. for the paths of its virtual folders. Lives until `shutdown`.
    pub plugin_id: unsafe extern "C" fn(host: *mut c_void) -> FmStr,
    /// A section of the navigation pane; see [`FmSidebarSection`].
    pub register_sidebar_section: unsafe extern "C" fn(host: *mut c_void, section: *const FmSidebarSection) -> FmStatus,
    /// Sets the entries of one of the plugin's navigation pane sections, replacing the previous ones (none: the
    /// section is not shown). Callable at any time from any thread.
    pub set_sidebar_entries: unsafe extern "C" fn(
        host: *mut c_void,
        section: FmStr,
        entries: *const FmSidebarEntry,
        count: usize,
    ) -> FmStatus,
    /// A virtual folder; see [`FmVirtualFolder`].
    pub register_virtual_folder: unsafe extern "C" fn(host: *mut c_void, folder: *const FmVirtualFolder) -> FmStatus,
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
    /// An event the plugin subscribed to ([`FmHostApi::subscribe`]) or the answer to a dialog, file operation,
    /// progress or setting; may be null. Must return quickly.
    pub event: Option<unsafe extern "C" fn(plugin: *mut c_void, event: *const FmEvent)>,
    /// Asks one of the plugin's providers ([`FmProvider`]) or virtual folders ([`FmVirtualFolder`]) for data: it hands
    /// the result to `sink` before it returns (or returns without calling it: nothing to show). May be null when the
    /// plugin registers neither.
    pub provide: Option<
        unsafe extern "C" fn(
            plugin: *mut c_void,
            request: *const FmProvideRequest,
            user: *mut c_void,
            sink: FmProvideSink,
        ) -> FmStatus,
    >,
}

/// How long a query (`get_list`, `get_windows`, `get_clipboard`) waits for filemar's answer.
pub const QUERY_TIMEOUT_MS: u32 = 3000;

/// Receives a string the host hands over; borrowed for the call.
pub type FmStrSink = unsafe extern "C" fn(user: *mut c_void, value: FmStr);
