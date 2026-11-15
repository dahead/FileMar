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
//!   settings, navigation pane sections, virtual folders, node types, fields, profiles, roots, surfaces) are local to the plugin and share one id space: ASCII letters, digits, `_`, `-` and `.`, at most 64
//!   bytes. Menus ([`FmMenu`], API 0.9) share it too.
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
//!   takes long ([`job`]); one function and one struct per file operation ([`ops`]); icons with several images
//!   – sizes, and one for dark themes ([`FmIcon::dark`]) –, an icon drawn over the icons of a node type's nodes
//!   ([`FmNodeType::overlay`], [`ICON_LINK`]); the place children are shown in ([`FmChildrenRequest::place`]) and
//!   nodes that expand in the navigation pane ([`FmNodeSection`], [`NODE_HAS_CHILDREN`]); requests about files
//!   asked about nodes with contents too ([`file`]), Properties and the preview of a node
//!   ([`FmHostApi::show_properties`], [`FmHostApi::show_preview`]); pictures in documents ([`LINE_IMAGE`]);
//!   operations on nodes ([`node_ops`]), one function each, turned on by the capabilities of the node types:
//!   activate, search, rename, delete, create ([`FmNodeType::creates`]) and copy / move inside one root;
//!   copy and move between real folders and nodes through filemar's file operations ([`FIELD_LENGTH`],
//!   [`FIELD_CHANGED`], [`FIELD_CREATED`]); node types with the role of a file or a folder ([`FmNodeType::role`]);
//!   what filemar offers around a level ([`level`]): its commands, commands taken over by the plugin
//!   ([`FmTakeover`]), the plugin's buttons, menu bar entries, background entries and status bar items for its
//!   levels only, menus of the plugin's own as submenus and drop-downs ([`FmMenu`], `parent` of every menu entry,
//!   [`FmButton::menu`]) and nodes as favorites; surfaces ([`surface`], [`FmSurface`]): views of the list area,
//!   pages of the preview pane and panes of the navigation pane that show the plugin's nodes ([`PLACE_PANE`]) or
//!   docked controls with a text editor and buttons ([`CONTROL_EDITOR`], [`CONTROL_BUTTON`]), live in both
//!   directions, offered around real folders and in the levels whose profile names them
//!   ([`FmProfile::surfaces`]); canvases the plugin draws ([`canvas`], [`SURFACE_CANVAS`]): display lists of
//!   rectangles, lines, polygons, text, icons and images with clips, transforms and opacities in theme colors
//!   ([`FmHostApi::canvas_present`], [`FmHostApi::canvas_transform`], [`FmHostApi::canvas_image`]), hit areas that
//!   are filemar's items, and their input, size, focus, visibility and motion as events of kinds without flags
//!   ([`canvas_events`]).
//!   The calls of 0.8 that these replace stay for the plugins of 0.8 until they are ported:
//!   [`FmPluginApi::provide`] for providers and virtual folders ([`FmVirtualFolder`], [`DATA_ITEMS`],
//!   [`VIRTUAL_PREFIX`] paths), [`FmColumn`].

pub mod actions;
pub mod canvas;
pub mod canvas_events;
pub mod command;
pub mod events;
pub mod file;
pub mod form;
pub mod general;
pub mod info;
pub mod job;
pub mod level;
pub mod node;
pub mod node_ops;
pub mod ops;
pub mod places;
pub mod provide;
pub mod request;
pub mod select;
pub mod surface;
pub mod tabs;
pub mod target;
pub mod ui;
pub mod view;

mod basic;
mod elements;
mod host_api;
mod plugin_api;

pub use actions::*;
pub use basic::{FmStatus, FmStr, FmStrList};
pub use canvas::*;
pub use canvas_events::*;
pub use command::*;
pub use elements::{Growable, elements, read_sized, read_struct};
pub use events::*;
pub use file::*;
pub use form::*;
pub use general::*;
pub use host_api::{FmHostApi, FmOperationFn};
pub use info::*;
pub use job::*;
pub use level::*;
pub use node::*;
pub use node_ops::*;
pub use ops::*;
pub use places::*;
pub use plugin_api::FmPluginApi;
pub use provide::*;
pub use request::*;
pub use select::*;
pub use surface::*;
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

/// Receives a string the host hands over; borrowed for the call.
pub type FmStrSink = unsafe extern "C" fn(user: *mut c_void, value: FmStr);
