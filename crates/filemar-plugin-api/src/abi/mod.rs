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
//!   `major << 16 | minor` ([`API_VERSION`]). The host refuses a different major, a newer minor and a minor below
//!   [`API_MINOR_MIN`] ([`host_runs`]).
//! - [`INIT_SYMBOL`] (`const FmPluginApi *filemar_plugin_init(const FmHostApi *host)`): called once on the plugin's
//!   thread. The plugin registers its contributions through `host` and returns its own function table, or null if it
//!   cannot start (it should log why first).
//!
//! # Rules
//!
//! - Strings are [`FmStr`]: UTF-8, not NUL-terminated, borrowed for the duration of the call only (copy what you
//!   keep). Strings the host returns ([`FmHostApi::storage_dir`], [`FmHostApi::language`]) live until `shutdown`.
//! - Every struct passed by pointer starts with `size`: the `size_of` the caller was built with. So do the elements
//!   of arrays ([`FmItem`], [`FmDocLine`], …, API 0.6): an array is walked by its elements' `size`, not by the
//!   reader's own `size_of` ([`elements`]), so later versions can add fields at their end. The host reads the
//!   smaller structs of a plugin built for an older minor with the fields it does not know as zero ([`Growable`]).
//! - The host calls a plugin's functions ([`FmPluginApi`]) from one thread at a time, never concurrently, and never
//!   after `shutdown`. A plugin may call the [`FmHostApi`] functions from any thread until `shutdown` returns; it
//!   stops its threads in `shutdown`. Calls after that do nothing (queries fail) and do not crash the host: the host
//!   keeps the table's context and the library loaded until it exits. A plugin turned off and on again is
//!   initialized again in the same library, so its global variables keep their values.
//! - No call has a time limit, but a plugin must stay alive in it: while a call runs, the host asks once a
//!   second, and every host function the plugin calls answers ([`FmHostApi::beat`] does nothing else). After a few
//!   unanswered requests the user is asked whether to wait or to turn the plugin off. Run long work on your own
//!   threads anyway – a call holds up the plugin's other calls.
//! - Queries that filemar answers (`get_list`, `get_selection(s)`, `get_windows`, `get_commands`, `get_trash`,
//!   `get_clipboard`) block the calling thread until the answer is there; the data is
//!   handed to a sink callback and borrowed for that callback only. Calls that report filemar's real outcome
//!   (`select`, `tab_action`, `window_action`, `run_command`, `undo`, `redo`, `cancel_operation`, `terminal_send`,
//!   `set_favorite`) block the same way. Blocking in `invoke` is allowed, but it holds up the plugin's other calls.
//! - Dialogs, file operations and progress run asynchronously: their functions return an id at once and the result
//!   comes later as an event (`EVENT_DIALOG`, `EVENT_OPERATION`, `EVENT_PROGRESS`), without subscribing.
//! - Windows, tabs and lists are addressed with [`FmListRef`] (API 0.5); an all-zero reference means the focused
//!   list of the window the user works in.
//! - Never unwind (C++ exceptions, Rust panics) across these functions: the host process would abort.
//! - Ids of contributions (commands, menu items, columns, marks, icons, buttons, toolbars, status items, providers,
//!   settings, navigation pane sections, virtual folders, node types, fields, profiles, roots) are local to the plugin and share one id space: ASCII letters, digits, `_`, `-` and `.`, at most 64
//!   bytes.
//! - Texts a plugin registers (titles, labels, descriptions) are translated by the host when the plugin ships a
//!   translation for filemar's language (`i18n/<language>.po` next to its library, a gettext catalog:
//!   `msgid "English"` / `msgstr "Deutsch"`).
//!
//! # Versions
//!
//! A plugin built for an older minor of the same major, down to [`API_MINOR_MIN`], runs unchanged on a newer host and
//! uses only what its version knows: nothing newer reaches it (no events, reasons or flags it cannot know), and a
//! new field reads as zero from it, which keeps the old behavior. A plugin raises its version only when it uses
//! something new. A change that breaks this (a field moved, a changed meaning) raises [`API_MINOR_MIN`] (while the
//! major is 0) or [`API_MAJOR`].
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
//! - 0.5: addressing windows, tabs and lists ([`target`]); full paths and groups of list items, selections of every
//!   list, filemar's commands and the trash ([`info`]); selecting by path, pattern, all, none and invert with add /
//!   remove / toggle modes ([`select`]); every file operation of filemar's engine with conflict policies, progress
//!   events, cancel, undo and redo ([`ops`]); tab and window actions ([`tabs`]); running commands, searching,
//!   Properties, Open with, terminals, favorites and the preview ([`general`]); progress in the status bar
//!   ([`PROGRESS_STATUS_BAR`]); per-item cell texts ([`FmFolderData`]) and tinted rows ([`MARK_TINT_ROW`]); editable
//!   virtual folders with a preselection and a default sort, grouping and view ([`FmVirtualFolder`],
//!   [`FmProvided::selected`]). Selection events come for every list.
//! - 0.6: array elements start with their `size` and are walked by it ([`elements`]), so they can grow;
//!   [`FmItem::bytes`] and [`FmTrashItem::bytes`] (before `size`); [`FmSidebarEntry::color_dark`];
//!   [`FOLDER_CHANGED`] names the items that changed; [`EVENT_SELECTION`] carries the number of selected items and
//!   their paths only up to [`EVENT_PATHS_MAX`]; the last of several dialog buttons is the cancel button
//!   ([`FmDialog`]); `translate` keeps only translations until `shutdown` and returns an untranslated text as it
//!   is; calls after `shutdown` do nothing instead of being undefined.
//! - 0.7: a file's own tab ([`PROVIDER_VIEWER`]): opened from the address bar, its text ([`DATA_TEXT`], editable
//!   with [`TEXT_EDITABLE`]) or a document, saving the edited text ([`PROVIDE_SAVE`], [`FmProvideRequest::text`],
//!   [`DATA_SAVED`]), errors for the user ([`DATA_ERROR`]); [`TAB_KIND_FILE`].
//! - 0.8: [`FmNavigate`] with the path of a file that a viewer provider shows opens the file's own tab
//!   ([`NAV_CURRENT`], [`NAV_NEW_TAB`]), so a plugin can offer it in the context menu.
//! - 0.9: one dialog ([`form`], [`FmForm`]) with any number of controls ([`FmControl`]) whose values come with
//!   the answer ([`FmDialogEvent`]), checked by filemar and live by the plugin ([`CONTROL_LIVE`],
//!   [`EVENT_DIALOG_CHANGED`], [`FmHostApi::dialog_field_error`]); dialogs that stay open while the plugin works
//!   with the answer ([`FORM_KEEP_OPEN`], [`FmHostApi::dialog_state`]); settings described as controls
//!   ([`FmHostApi::define_setting`]); stored secrets
//!   ([`FmHostApi::secret_set`], [`FmHostApi::secret_get`], [`FmHostApi::secret_delete`]); nodes ([`node`]): node
//!   types, fields, profiles and roots the plugin defines, nodes named by addresses in every call, selection and
//!   event; requests about nodes ([`request`]), one function and one answer each, as jobs with progress and cancel
//!   ([`FmHostApi::job_progress`], [`EVENT_JOB_CANCELLED`], [`EVENT_JOB_PAUSED`], [`EVENT_JOB_RESUMED`]); children
//!   filemar holds and the plugin updates in place ([`ROOT_CACHE`], [`FmHostApi::nodes_changed`],
//!   [`FmHostApi::get_held_nodes`], [`EVENT_NODE_RELEASED`]); reading any file, real or a node
//!   ([`FmHostApi::read`]); the heartbeat ([`FmHostApi::beat`]); requests about files ([`file`]), one function and
//!   one answer each, as jobs: icon, thumbnail, preview, Properties rows, what a file's tab shows and saving it;
//!   one struct per event ([`events`], [`FmPluginApi::on_event`]); jobs with one vocabulary for everything that
//!   takes long ([`job`]); one function and one struct per file operation ([`ops`]).
//!   The calls of 0.8 that these replace stay for the plugins of 0.8 until they are ported:
//!   [`FmPluginApi::provide`] for providers and virtual folders ([`FmVirtualFolder`], [`DATA_ITEMS`],
//!   [`VIRTUAL_PREFIX`] paths), [`FmColumn`].

pub mod actions;
pub mod command;
pub mod events;
pub mod file;
pub mod form;
pub mod general;
pub mod info;
pub mod job;
pub mod node;
pub mod ops;
pub mod places;
pub mod provide;
pub mod request;
pub mod select;
pub mod tabs;
pub mod target;
pub mod ui;
pub mod view;

mod basic;
mod elements;

pub use actions::*;
pub use basic::{FmStatus, FmStr, FmStrList};
pub use command::*;
pub use elements::{Growable, elements, read_sized, read_struct};
pub use events::*;
pub use file::*;
pub use form::*;
pub use general::*;
pub use info::*;
pub use job::*;
pub use node::*;
pub use ops::*;
pub use places::*;
pub use provide::*;
pub use request::*;
pub use select::*;
pub use tabs::*;
pub use target::*;
pub use ui::*;
pub use view::*;

use std::ffi::c_void;

/// Major API version: changes break plugins built for another major.
pub const API_MAJOR: u16 = 0;
/// Minor API version: additions; plugins built for an older minor down to [`API_MINOR_MIN`] keep running.
pub const API_MINOR: u16 = 9;
/// The oldest minor version of [`API_MAJOR`] the host still runs.
pub const API_MINOR_MIN: u16 = 8;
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

/// Whether this host runs a plugin built for API `major.minor`.
pub const fn host_runs(major: u16, minor: u16) -> bool {
    major == API_MAJOR && minor >= API_MINOR_MIN && minor <= API_MINOR
}

/// Splits a packed version into `(major, minor)`.
pub const fn unpack_version(version: u32) -> (u16, u16) {
    ((version >> 16) as u16, version as u16)
}

/// Log levels for [`FmHostApi::log`].
pub const LOG_ERROR: u32 = 1;
pub const LOG_WARN: u32 = 2;
pub const LOG_INFO: u32 = 3;
pub const LOG_DEBUG: u32 = 4;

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
    /// `text` in filemar's language from the plugin's translations (`i18n/<language>.po`); `text` itself when there
    /// is none. A translation lives until `shutdown`; `text` returned as it is lives only as long as the argument
    /// (API 0.6: before, every result was kept until `shutdown`, so changing texts made the host grow).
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
    /// Changes a status bar item's text and tooltip (paced like `progress_update`).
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
    /// The state of a list ([`FmListRef`]; null: the focused list of the window the user works in), handed to
    /// `sink`. `NOT_FOUND` when there is no such list; `FAILED` when its names and paths exceed 32 MB. Blocks until
    /// filemar answered.
    pub get_list: unsafe extern "C" fn(
        host: *mut c_void,
        list: *const FmListRef,
        user: *mut c_void,
        sink: FmListSink,
    ) -> FmStatus,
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
    /// Selects items of a list; see [`FmSelect`]. Blocks until filemar answered; writes the number of matched items
    /// to `matched` (may be null).
    pub select: unsafe extern "C" fn(host: *mut c_void, select: *const FmSelect, matched: *mut u64) -> FmStatus,
    /// Reads the lists showing `folder` again (empty: the active list of the window the user works in). A virtual
    /// folder of the plugin without an argument refreshes it with every argument.
    pub refresh: unsafe extern "C" fn(host: *mut c_void, folder: FmStr) -> FmStatus,
    /// Opens a file with its default application, or shows a folder in the active list.
    pub open: unsafe extern "C" fn(host: *mut c_void, path: FmStr) -> FmStatus,
    /// Runs a file operation with filemar's engine (progress, conflicts, undo); returns its id (0: refused, e.g. an
    /// invalid argument or a kind this filemar does not support). The result comes as an `EVENT_OPERATION` event with
    /// that id. See [`FmFileOperation`].
    pub file_operation: unsafe extern "C" fn(host: *mut c_void, operation: *const FmFileOperation) -> u64,
    /// Shows a notification in the window the user works in (`LOG_*` level: error, warning, information).
    pub notify: unsafe extern "C" fn(host: *mut c_void, level: u32, title: FmStr, text: FmStr),
    /// Shows a progress card for long work (with [`PROGRESS_STATUS_BAR`]: a bar in the status bar); returns its id
    /// (0: unknown flags). With [`PROGRESS_CANCELLABLE`] it can be cancelled: a click sends `EVENT_PROGRESS` and
    /// makes `progress_cancelled` true.
    pub progress_start: unsafe extern "C" fn(host: *mut c_void, title: FmStr, flags: u32) -> u64,
    /// Moves the progress (`fraction` 0..=1; below 0: unknown) and sets its text (empty: unchanged). Call it as often
    /// as you like: the host sends at most ten updates a second per card, the newest last.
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
    // ---- Information (API 0.5) ----
    /// The selection of a list (null: the focused list of the window the user works in), handed to `sink` as one
    /// [`FmSelectionInfo`]. `NOT_FOUND` when there is no such list; `FAILED` when its paths exceed 32 MB (for
    /// `get_selections`: all lists together). Blocks until filemar answered.
    pub get_selection: unsafe extern "C" fn(
        host: *mut c_void,
        list: *const FmListRef,
        user: *mut c_void,
        sink: FmSelectionsSink,
    ) -> FmStatus,
    /// The selections of every list: each tab of each window and each shown second list. Blocks.
    pub get_selections: unsafe extern "C" fn(host: *mut c_void, user: *mut c_void, sink: FmSelectionsSink) -> FmStatus,
    /// filemar's built-in commands ([`FmCommandInfo`]) for `run_command`. Blocks.
    pub get_commands: unsafe extern "C" fn(host: *mut c_void, user: *mut c_void, sink: FmCommandsSink) -> FmStatus,
    /// The items of the trash, newest first ([`FmTrashItem`]). `UNSUPPORTED` where the platform has no trash to
    /// list. Blocks.
    pub get_trash: unsafe extern "C" fn(host: *mut c_void, user: *mut c_void, sink: FmTrashSink) -> FmStatus,
    // ---- File operations (API 0.5, [`ops`]) ----
    /// Cancels one of the plugin's file operations (as the user's Cancel on its card; its
    /// `EVENT_OPERATION` follows). `NOT_FOUND` when it ended already or is not the plugin's. Blocks.
    pub cancel_operation: unsafe extern "C" fn(host: *mut c_void, id: u64) -> FmStatus,
    /// Undoes the last step on the undo stack of `window` (empty: the window the user works in), like Ctrl+Z – the
    /// user's steps too. `NOT_FOUND` when there is nothing to undo or no such window. Blocks until the undo started.
    pub undo: unsafe extern "C" fn(host: *mut c_void, window: FmStr) -> FmStatus,
    /// Redoes the last undone step of `window`, like Ctrl+Y; as `undo`.
    pub redo: unsafe extern "C" fn(host: *mut c_void, window: FmStr) -> FmStatus,
    // ---- Tabs and windows (API 0.5, [`tabs`]) ----
    /// An action on a tab or one of its lists; see [`FmTabAction`]. Writes the outcome to `status` (may be null):
    /// `NOT_FOUND` for an unknown tab, group or column. Returns the new group's id for `TAB_NEW_GROUP`, else 0.
    /// Blocks.
    pub tab_action: unsafe extern "C" fn(host: *mut c_void, action: *const FmTabAction, status: *mut FmStatus) -> u64,
    /// `WINDOW_FOCUS` or `WINDOW_CLOSE` on `window` (empty: the window the user works in). Blocks.
    pub window_action: unsafe extern "C" fn(host: *mut c_void, window: FmStr, kind: u32) -> FmStatus,
    // ---- General (API 0.5, [`general`]) ----
    /// Runs one of filemar's commands by id ([`FmCommandInfo::id`]) in `window` (empty: the window the user works
    /// in), like its shortcut. `NOT_FOUND` for an unknown id, `UNSUPPORTED` while it is disabled, `FAILED` while a
    /// dialog or another overlay is open. Blocks.
    pub run_command: unsafe extern "C" fn(host: *mut c_void, window: FmStr, id: FmStr) -> FmStatus,
    /// Starts a search; see [`FmSearch`].
    pub start_search: unsafe extern "C" fn(host: *mut c_void, search: *const FmSearch) -> FmStatus,
    /// Opens the Properties dialog of `paths` (full paths) in the window the user works in.
    pub show_properties: unsafe extern "C" fn(host: *mut c_void, paths: FmStrList) -> FmStatus,
    /// Shows the "Open with" choice for the file `path`.
    pub open_with: unsafe extern "C" fn(host: *mut c_void, path: FmStr) -> FmStatus,
    /// Opens a terminal in `folder` (empty: the folder of the focused list): `TERMINAL_*`.
    pub open_terminal: unsafe extern "C" fn(host: *mut c_void, folder: FmStr, place: u32) -> FmStatus,
    /// Types `text` into the active terminal of the tab `list` names (a terminal tab, or the tab's terminal panel)
    /// as if the user typed it (`"\r"` runs a line). `NOT_FOUND` when it has none. Blocks.
    pub terminal_send: unsafe extern "C" fn(host: *mut c_void, list: *const FmListRef, text: FmStr) -> FmStatus,
    /// Adds (`on` 1) or removes (`on` 0) `path` as a favorite of the kind `FAVORITE_*`. Blocks.
    pub set_favorite: unsafe extern "C" fn(host: *mut c_void, path: FmStr, kind: u32, on: u32) -> FmStatus,
    /// Shows the preview of the file `path`: `PREVIEW_*`.
    pub show_preview: unsafe extern "C" fn(host: *mut c_void, path: FmStr, place: u32) -> FmStatus,
    // ---- Forms (API 0.9, [`form`]) ----
    /// Shows `text` as the error of the control `field` of the open dialog `dialog` (empty: no error); the default
    /// button stays off while a control has one. Nothing happens once the dialog is closed.
    pub dialog_field_error: unsafe extern "C" fn(host: *mut c_void, dialog: u64, field: FmStr, text: FmStr) -> FmStatus,
    /// The state of the open dialog `dialog` shown with `FORM_KEEP_OPEN`: `DIALOG_BUSY` / `DIALOG_ERROR` with
    /// `text`, or `DIALOG_CLOSE`. Nothing happens once the dialog is closed.
    pub dialog_state: unsafe extern "C" fn(host: *mut c_void, dialog: u64, state: u32, text: FmStr) -> FmStatus,
    /// Stores `value` (at most [`SECRET_MAX_BYTES`]) under `key` (an id) in the user's credential store, replacing
    /// what was stored there ([`form`]). Blocks until it is stored – the store may ask the user to unlock it first –,
    /// so call it from a thread of your own, never from `invoke` or `event`. `UNSUPPORTED`: there is no store (no
    /// keyring running); `FAILED`: the store refused (the plugin's log says why).
    pub secret_set: unsafe extern "C" fn(host: *mut c_void, key: FmStr, value: FmStr) -> FmStatus,
    /// Hands the value stored under `key` to `sink`, borrowed for the call (overwrite your copy once it is used).
    /// `NOT_FOUND`: nothing is stored. Blocks like `secret_set`.
    pub secret_get: unsafe extern "C" fn(host: *mut c_void, key: FmStr, user: *mut c_void, sink: FmStrSink) -> FmStatus,
    /// Removes the value stored under `key`; nothing stored is no error. Blocks like `secret_set`.
    pub secret_delete: unsafe extern "C" fn(host: *mut c_void, key: FmStr) -> FmStatus,
    // ---- Nodes (API 0.9, [`node`]) ----
    /// Registers a node type ([`FmNodeType`]), at any time from any thread; an id registered before is replaced.
    pub register_node_type: unsafe extern "C" fn(host: *mut c_void, node_type: *const FmNodeType) -> FmStatus,
    /// Registers a field ([`FmField`]), at any time from any thread; an id registered before is replaced.
    pub register_field: unsafe extern "C" fn(host: *mut c_void, field: *const FmField) -> FmStatus,
    /// Registers a profile ([`FmProfile`]), at any time from any thread; an id registered before is replaced and
    /// lists showing children with it follow. Its fields must be registered.
    pub register_profile: unsafe extern "C" fn(host: *mut c_void, profile: *const FmProfile) -> FmStatus,
    /// Registers a root ([`FmRoot`]); its node type and profile must be registered.
    pub register_root: unsafe extern "C" fn(host: *mut c_void, root: *const FmRoot) -> FmStatus,
    /// The path that names the node `address` in every call that takes a path (`navigate`, `select`, `refresh`,
    /// `nodes_changed`, …), handed to `sink`. Does not block.
    pub node_path: unsafe extern "C" fn(
        host: *mut c_void,
        address: *const FmAddress,
        user: *mut c_void,
        sink: FmStrSink,
    ) -> FmStatus,
    /// The node that `path` names – as selections, invocations and events name nodes –, handed to `sink`.
    /// `NOT_FOUND`: not a node of this plugin (e.g. a real file). Does not block.
    pub node_address:
        unsafe extern "C" fn(host: *mut c_void, path: FmStr, user: *mut c_void, sink: FmAddressSink) -> FmStatus,
    /// From any thread: children of the container `path` were added, changed or removed ([`FmNodeChanges`]). Lists
    /// showing them and children filemar holds change in place, keeping the selection and the scroll position.
    pub nodes_changed: unsafe extern "C" fn(host: *mut c_void, path: FmStr, changes: *const FmNodeChanges) -> FmStatus,
    /// From any thread: what the container `path` says about itself changed: lists showing its children, tabs and
    /// the address bar follow. Replaces the whole description.
    pub description_changed:
        unsafe extern "C" fn(host: *mut c_void, path: FmStr, description: *const FmDescription) -> FmStatus,
    /// The paths of every container of the plugin whose children a list shows or filemar holds. Blocks until
    /// filemar answered.
    pub get_held_nodes: unsafe extern "C" fn(host: *mut c_void, user: *mut c_void, sink: FmStrListSink) -> FmStatus,
    // ---- Answers to requests (API 0.9, [`request`]); all from any thread ----
    /// Children of a container (`children`) in any number of batches, `done` 1 with the last; or the one node of
    /// `stat`, with `done` 1. `NOT_FOUND` from every answer function: the job ended or was cancelled.
    pub answer_nodes:
        unsafe extern "C" fn(host: *mut c_void, job: u64, nodes: *const FmNode, count: usize, done: u32) -> FmStatus,
    /// A message instead of children (`children`), e.g. "Not connected", shown in the empty list; `command`: the
    /// id of one of the plugin's commands, shown as a button below it (empty: none). Ends the job.
    pub answer_message: unsafe extern "C" fn(host: *mut c_void, job: u64, text: FmStr, command: FmStr) -> FmStatus,
    /// What a node says about itself (`describe`); null: every field at its default.
    pub answer_description:
        unsafe extern "C" fn(host: *mut c_void, job: u64, description: *const FmDescription) -> FmStatus,
    /// The node a typed address names (`resolve`).
    pub answer_address: unsafe extern "C" fn(host: *mut c_void, job: u64, address: *const FmAddress) -> FmStatus,
    /// Bytes of what a node holds (`read`), at most `STREAM_CHUNK_MAX`; `end` 1, or no bytes: it ends there.
    pub answer_bytes:
        unsafe extern "C" fn(host: *mut c_void, job: u64, bytes: *const u8, count: usize, end: u32) -> FmStatus,
    /// The bytes of a `write` were taken, all of them; or the text of a `save` was written.
    pub answer_done: unsafe extern "C" fn(host: *mut c_void, job: u64) -> FmStatus,
    /// The request failed: why, in filemar's language – filemar shows it to the user. Ends every job.
    pub answer_error: unsafe extern "C" fn(host: *mut c_void, job: u64, text: FmStr) -> FmStatus,
    /// How far the open job `job` is: `fraction` 0..=1 (below 0: unknown), `done` of `total` units of the job's
    /// own (nodes, bytes; 0: not counted) and the item it works on (may be empty). Call it as often as you like:
    /// filemar gets at most ten a second per job, the newest last.
    pub job_progress: unsafe extern "C" fn(
        host: *mut c_void,
        job: u64,
        fraction: f64,
        done: u64,
        total: u64,
        item: FmStr,
    ) -> FmStatus,
    /// From any thread: up to `length` bytes (at most `STREAM_CHUNK_MAX`) from `offset` of the file `path` – a
    /// real file's full path, or the path of a node of any plugin (filemar asks its plugin) –, handed to `sink`
    /// once. Fewer bytes than asked without `end`: ask for the rest. Blocks until the bytes are there, however
    /// long the node's plugin takes, so call it from a thread of your own unless the file is a real one.
    /// `NOT_FOUND`: no such file, or its plugin does not run; `UNSUPPORTED`: its node type cannot be read
    /// (`CAN_READ`); `FAILED`: reading failed (the plugin's log says why); `DEADLOCK`: one of the plugin's own
    /// nodes read on the thread of its calls, which would have to answer; `CANCELLED`: filemar cancelled `job`,
    /// the job of the plugin this read serves (0: none).
    pub read: unsafe extern "C" fn(
        host: *mut c_void,
        job: u64,
        path: FmStr,
        offset: u64,
        length: u64,
        user: *mut c_void,
        sink: FmBytesSink,
    ) -> FmStatus,
    /// From any thread: the plugin is alive. Call it about once a second from the thread of a call that works for
    /// long without calling the host.
    pub beat: unsafe extern "C" fn(host: *mut c_void),
    // ---- Answers to requests about files (API 0.9, [`file`]); all from any thread ----
    /// An icon (`icon`), a thumbnail (`thumbnail`) or a preview that is an image (`preview`).
    pub answer_image: unsafe extern "C" fn(host: *mut c_void, job: u64, image: *const FmImage) -> FmStatus,
    /// A preview that is a document (`preview`), or what a file's tab shows read-only (`viewer`).
    pub answer_document: unsafe extern "C" fn(host: *mut c_void, job: u64, document: *const FmDocument) -> FmStatus,
    /// The rows of a Properties section (`properties`); none: the section is not shown.
    pub answer_rows: unsafe extern "C" fn(host: *mut c_void, job: u64, rows: *const FmRow, count: usize) -> FmStatus,
    /// The text a file's tab shows (`viewer`).
    pub answer_text: unsafe extern "C" fn(host: *mut c_void, job: u64, text: *const FmText) -> FmStatus,
    // ---- Jobs (API 0.9, [`job`]) ----
    /// Starts work of the plugin's own as a job and shows it ([`FmJobStart`]); writes its number to `job`. Report
    /// with `job_progress`, end it with `job_end`. `UNSUPPORTED`: an unknown flag.
    pub job_start: unsafe extern "C" fn(host: *mut c_void, start: *const FmJobStart, job: *mut u64) -> FmStatus,
    /// The work started with `job_start` is over – done, failed or cancelled: its card goes. `NOT_FOUND`: no such
    /// work of the plugin.
    pub job_end: unsafe extern "C" fn(host: *mut c_void, job: u64) -> FmStatus,
    /// Cancels a file operation the plugin asked for, as the user's Cancel on its card; its `EVENT_JOB_ENDED`
    /// follows. `NOT_FOUND`: it ended already or is not the plugin's. Blocks until filemar answered.
    pub job_cancel: unsafe extern "C" fn(host: *mut c_void, job: u64) -> FmStatus,
    // ---- File operations (API 0.9, [`ops`]): each writes the number of its job to `job` (may be null) ----
    // `INVALID_ARGUMENT`: something the operation needs is missing; `UNSUPPORTED`: an unknown flag, policy or
    // format, or a node where a real file is needed.
    /// Copies items into a folder.
    pub op_copy: FmOperationFn<FmTransfer>,
    /// Moves items into a folder.
    pub op_move: FmOperationFn<FmTransfer>,
    /// Copies each item to a full path of its own.
    pub op_copy_as: FmOperationFn<FmCopyAs>,
    /// Renames items as one undo step.
    pub op_rename: FmOperationFn<FmRename>,
    /// Moves items to the trash.
    pub op_trash: FmOperationFn<FmRemove>,
    /// Deletes items permanently; filemar asks the user first.
    pub op_delete: FmOperationFn<FmRemove>,
    /// Writes items into a new archive.
    pub op_compress: FmOperationFn<FmCompress>,
    /// Extracts archives into a folder.
    pub op_extract: FmOperationFn<FmExtract>,
    /// Creates a folder.
    pub op_new_folder: FmOperationFn<FmCreate>,
    /// Creates an empty file.
    pub op_new_file: FmOperationFn<FmCreate>,
    /// Creates links to items: shortcuts on Windows, symbolic links on Linux.
    pub op_link: FmOperationFn<FmLink>,
    /// Creates symbolic links to items.
    pub op_symlink: FmOperationFn<FmLink>,
    /// Restores items of the trash to their original places.
    pub op_restore: FmOperationFn<FmRestore>,
    /// Empties the trash; filemar asks the user first.
    pub op_empty_trash:
        unsafe extern "C" fn(host: *mut c_void, options: *const FmOperationOptions, job: *mut u64) -> FmStatus,
    /// Changes attributes and times of items.
    pub op_set_attributes: FmOperationFn<FmSetAttributes>,
    // ---- Dialogs and settings (API 0.9, [`form`]) ----
    /// Shows a dialog in the window the user works in ([`FmForm`]) and writes its id to `dialog`. The answer comes
    /// as an `EVENT_DIALOG` event with that id.
    pub show_form: unsafe extern "C" fn(host: *mut c_void, form: *const FmForm, dialog: *mut u64) -> FmStatus,
    /// A setting on the plugin's settings page, described as a control ([`FmControl`]: a text, a number, a check
    /// box or a drop-down; `UNSUPPORTED` for the other kinds and for flags).
    pub define_setting: unsafe extern "C" fn(host: *mut c_void, setting: *const FmControl) -> FmStatus,
}

/// A file operation of API 0.9 ([`ops`]): what it works on, the options every operation takes (null: the
/// defaults – ask about conflicts, select nothing, the window the user works in) and where the number of its job
/// goes (may be null).
pub type FmOperationFn<T> = unsafe extern "C" fn(
    host: *mut c_void,
    operation: *const T,
    options: *const FmOperationOptions,
    job: *mut u64,
) -> FmStatus;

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
    /// Events of a plugin built for API 0.8: one it subscribed to ([`FmHostApi::subscribe`]) or the answer to a
    /// dialog, file operation, progress or setting; may be null. Must return quickly.
    pub event: Option<unsafe extern "C" fn(plugin: *mut c_void, event: *const FmEvent)>,
    /// Asks one of the plugin's virtual folders ([`FmVirtualFolder`]) – and, a plugin built for API 0.8, one of
    /// its providers ([`FmProvider`]) – for data: it hands the result to `sink` before it returns (or returns
    /// without calling it: nothing to show). May be null when the plugin registers neither. A plugin of API 0.9
    /// is asked about files with the functions of [`file`].
    pub provide: Option<
        unsafe extern "C" fn(
            plugin: *mut c_void,
            request: *const FmProvideRequest,
            user: *mut c_void,
            sink: FmProvideSink,
        ) -> FmStatus,
    >,
    // ---- Requests about nodes (API 0.9, [`request`]); each may be null ----
    /// The children of a container.
    pub children: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmChildrenRequest) -> FmStatus>,
    /// What a node says about itself.
    pub describe: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmDescribeRequest) -> FmStatus>,
    /// The node a typed address names.
    pub resolve: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmResolveRequest) -> FmStatus>,
    /// One node as it is now.
    pub stat: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmStatRequest) -> FmStatus>,
    /// Bytes of what a node holds.
    pub read: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmReadRequest) -> FmStatus>,
    /// Bytes to take into a node.
    pub write: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmWriteRequest) -> FmStatus>,
    // ---- Requests about files (API 0.9, [`file`]); each may be null ----
    /// The icon of a file type.
    pub icon: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmIconRequest) -> FmStatus>,
    /// The thumbnail of a file.
    pub thumbnail: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmThumbnailRequest) -> FmStatus>,
    /// The preview of a file or folder.
    pub preview: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmPreviewRequest) -> FmStatus>,
    /// The rows of a Properties section.
    pub properties: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmPropertiesRequest) -> FmStatus>,
    /// What a file's own tab shows.
    pub viewer: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmViewerRequest) -> FmStatus>,
    /// Writes the text edited in a file's tab.
    pub save: Option<unsafe extern "C" fn(plugin: *mut c_void, request: *const FmSaveRequest) -> FmStatus>,
    /// Something happened (API 0.9, [`events`]): `kind` is one `EVENT_*` flag and `event` points to the struct of
    /// that kind, valid for the call. An event the plugin subscribed to ([`FmHostApi::subscribe`]), or one that
    /// always comes; may be null. Must return quickly. A kind the plugin does not know is not for it.
    pub on_event: Option<unsafe extern "C" fn(plugin: *mut c_void, kind: u32, event: *const c_void)>,
}

/// Receives a string the host hands over; borrowed for the call.
pub type FmStrSink = unsafe extern "C" fn(user: *mut c_void, value: FmStr);
