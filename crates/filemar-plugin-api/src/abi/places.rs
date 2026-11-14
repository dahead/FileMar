//! Places of a plugin's own (API 0.4): sections of the navigation pane with entries the plugin sets at any time, and
//! virtual folders – lists of items the plugin names (files and folders anywhere, e.g. every file with a tag).
//!
//! A virtual folder's path is [`VIRTUAL_PREFIX`], the plugin's id, `/`, the folder's id and optionally `/` and an
//! argument of the plugin's choice: `::Plugin:tags/tag/Red`. filemar asks the plugin for its items through
//! [`super::FmPluginApi::provide`] (`PROVIDER_FOLDER`) whenever a list shows or refreshes it; the items keep their
//! real paths, so opening, copying, the Properties and the plugin's context menu entries work on the real files.

use super::FmStr;

/// Start of the path of a plugin's virtual folder.
pub const VIRTUAL_PREFIX: &str = "::Plugin:";

/// A section of the navigation pane, shown after filemar's sections while it has entries
/// ([`super::FmHostApi::set_sidebar_entries`]). The user can collapse and hide it.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmSidebarSection {
    pub size: usize,
    pub id: FmStr,
    /// The section's header, in filemar's language.
    pub title: FmStr,
}

/// An entry of a plugin's navigation pane section: a click shows `path` (a folder, or a virtual folder of the
/// plugin), a middle click shows it in a new tab. Its context menu holds the plugin's menu items for
/// `MENU_OWN_ENTRIES` (invoked with `path` as the selection).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmSidebarEntry {
    pub size: usize,
    pub label: FmStr,
    pub path: FmStr,
    /// Shown on hover; may be empty.
    pub tooltip: FmStr,
    /// Id of a registered icon; empty: a dot in `color`, or a folder icon when `color` is 0 too.
    pub icon: FmStr,
    /// `0xAARRGGBB`; alpha 0: none.
    pub color: u32,
    /// `color` in a dark theme; alpha 0: `color` (API 0.6).
    pub color_dark: u32,
}

/// [`FmVirtualFolder::flags`]: the list shows the "Folder" column (each item's folder), like search results.
pub const VIRTUAL_FOLDER_COLUMN: u32 = 1 << 0;
/// The items can be changed in the folder (API 0.5): Delete (to the trash), Shift+Delete, Cut, Copy, Rename,
/// dragging out and the context menu act on the items' real paths. New folder and Paste stay disabled. After every
/// file operation that touched the real paths of the items, filemar asks the plugin for the items again
/// (`PROVIDE_REFRESH`).
pub const VIRTUAL_EDITABLE: u32 = 1 << 1;
/// All virtual folder flags this API version knows ([`super::VIRTUAL_CACHE`]: API 0.9).
pub const VIRTUAL_ALL: u32 = VIRTUAL_FOLDER_COLUMN | VIRTUAL_EDITABLE | super::VIRTUAL_CACHE;

/// A virtual folder of the plugin; see the module docs. Without [`VIRTUAL_EDITABLE`] it is read-only: nothing can be
/// created, pasted, renamed or deleted in it. Nothing can be created or pasted in any virtual folder.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmVirtualFolder {
    pub size: usize,
    pub id: FmStr,
    /// Its name (address bar, tab, window title); with an argument the argument is shown after it
    /// (`Tags › Red`) and names the tab.
    pub title: FmStr,
    /// Id of a registered icon (tab, address bar); empty: a folder icon.
    pub icon: FmStr,
    /// `VIRTUAL_*` flags.
    pub flags: u32,
    /// The sort column when a list shows the folder for the first time (see [`super::COLUMN_PLUGIN_PREFIX`]);
    /// empty: the list's sort stays (API 0.5).
    pub sort: FmStr,
    /// `SORT_*` for `sort`.
    pub sort_order: u32,
    /// The grouping when a list shows the folder for the first time: the id of one of the plugin's columns with
    /// `COLUMN_GROUP` (without the `plugin:` prefix); empty: the list's grouping stays (API 0.5).
    pub group_by: FmStr,
    /// The view when a list shows the folder for the first time: `VIEW_*`; `VIEW_DEFAULT`: the list's view stays
    /// (API 0.5).
    pub view: u32,
    /// API 0.9, required from 0.9 on: the folder is a virtual file system ([`super::vfs`]) whose addresses start
    /// with this scheme and `://` (`sftp`, `tags`): lowercase ASCII letters, digits, `+`, `-` and `.`, starting with
    /// a letter, at most 32 bytes. The first plugin to register a scheme keeps it; filemar refuses a later
    /// registration of it with a warning naming the plugin that owns it.
    pub scheme: FmStr,
    /// API 0.9: what joins the segments of the folder's addresses (`/` for SFTP, `\` for a registry, `.` for SQL);
    /// not empty, at most 8 bytes.
    pub separator: FmStr,
    /// API 0.9, required from 0.9 on: the id of a registered profile ([`super::FmProfile`]) for the levels that
    /// name none. `sort`, `sort_order`, `group_by`, `view` and the flags [`VIRTUAL_FOLDER_COLUMN`] and
    /// [`VIRTUAL_EDITABLE`] are the profile's matter then and must be empty / zero here.
    pub profile: FmStr,
}
