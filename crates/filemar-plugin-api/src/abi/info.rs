//! What a plugin can learn about filemar: the items and selection of a list, the windows and their tabs, the
//! theme's colors and the clipboard. Lists and windows are asked of filemar (the call blocks until it answered);
//! the theme is known to the host and returned at once. API 0.5 adds selections ([`super::select`]), filemar's
//! commands ([`super::general`]) and the trash ([`super::ops`]).

use super::{FmStr, FmStrList};
use std::ffi::c_void;

/// [`FmItem::flags`]: a folder.
pub const ITEM_DIRECTORY: u32 = 1 << 0;
/// A symbolic link or junction.
pub const ITEM_LINK: u32 = 1 << 1;
pub const ITEM_HIDDEN: u32 = 1 << 2;
pub const ITEM_READONLY: u32 = 1 << 3;
pub const ITEM_SYSTEM: u32 = 1 << 4;

/// One item of a list of files ([`super::FmHostApi::get_list`]).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmItem {
    pub size: usize,
    /// The item's name (not its path).
    pub name: FmStr,
    /// The item's full real path, also in search results and virtual folders (API 0.5).
    pub path: FmStr,
    /// The name of the item's group when the list is grouped; empty otherwise (API 0.5).
    pub group: FmStr,
    /// Size in bytes (0 for folders whose size was not calculated); `size` before API 0.6.
    pub bytes: u64,
    /// Last write time, seconds since the Unix epoch.
    pub modified: i64,
    /// Creation time, seconds since the Unix epoch; 0: not recorded by the file system.
    pub created: i64,
    /// `ITEM_*`.
    pub flags: u32,
}

/// The state of a list: its folder, the items it shows (in the shown order, after filters), the selection and the
/// focused item.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmListInfo {
    pub size: usize,
    /// Id of the window.
    pub window: FmStr,
    /// Id of the tab; for the second list its window's active tab (API 0.5).
    pub tab: u64,
    /// [`super::PANE_TAB`] or [`super::PANE_SECOND`] (API 0.5).
    pub pane: u32,
    /// The folder: a path, or a virtual folder such as `trash:`.
    pub folder: FmStr,
    pub items: *const FmItem,
    pub item_count: usize,
    /// Indexes into `items` of the selected items.
    pub selected: *const u32,
    pub selected_count: usize,
    /// Index of the focused item; -1: none.
    pub focused: i64,
}

/// Receives a list's state; everything is borrowed for the call.
pub type FmListSink = unsafe extern "C" fn(user: *mut c_void, list: *const FmListInfo);

/// The state of a list that shows nodes ([`super::FmHostApi::get_node_list`], API 0.9): the container, the nodes
/// it shows (in the shown order, after filters), the selection and the focused node.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmNodeListInfo {
    pub size: usize,
    /// Id of the window.
    pub window: FmStr,
    /// Id of the tab; for the second list its window's active tab.
    pub tab: u64,
    /// [`super::PANE_TAB`] or [`super::PANE_SECOND`].
    pub pane: u32,
    /// The path of the container whose children the list shows.
    pub container: FmStr,
    /// The id of the plugin the nodes are of: the ids of node types and fields are that plugin's.
    pub plugin: FmStr,
    /// The ids of the fields the nodes' values follow, in that order.
    pub fields: FmStrList,
    /// The nodes; `node_count` elements walked by their `size`. The path of one is its container's with its chain
    /// and id ([`super::FmHostApi::node_address`], [`super::FmHostApi::node_path`]).
    pub nodes: *const super::FmNode,
    pub node_count: usize,
    /// Indexes into `nodes` of the selected nodes.
    pub selected: *const u32,
    pub selected_count: usize,
    /// Index of the focused node; -1: none.
    pub focused: i64,
}

/// Receives the state of a list of nodes; everything is borrowed for the call.
pub type FmNodeListSink = unsafe extern "C" fn(user: *mut c_void, list: *const FmNodeListInfo);

/// [`FmTabInfo::kind`]: the tab shows a folder (also an archive, a search or a drive list).
pub const TAB_KIND_FOLDER: u32 = 1;
/// The tab is a terminal (shell) tab.
pub const TAB_KIND_TERMINAL: u32 = 2;
/// The tab shows a virtual folder (`trash:`, a plugin's virtual folder).
pub const TAB_KIND_VIRTUAL: u32 = 3;
/// The tab shows a file in a plugin's viewer ([`super::PROVIDER_VIEWER`], API 0.7); its folder is the file's path.
pub const TAB_KIND_FILE: u32 = 4;

/// A tab of a window.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmTabInfo {
    pub size: usize,
    /// Unique within the filemar process, never 0.
    pub id: u64,
    pub title: FmStr,
    /// The folder it shows; empty for a terminal tab.
    pub folder: FmStr,
    /// The name of its tab group; empty: none.
    pub group: FmStr,
    /// 1 for the window's active tab.
    pub active: u32,
    /// 1 for a pinned tab (API 0.5).
    pub pinned: u32,
    /// Id of its tab group, unique within the window; 0: none (API 0.5).
    pub group_id: u64,
    /// The view of its list: `VIEW_*` (API 0.5).
    pub view: u32,
    /// `TAB_KIND_*` (API 0.5).
    pub kind: u32,
}

/// A window of filemar.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmWindowInfo {
    pub size: usize,
    pub id: FmStr,
    /// 1 for the window the user works in (the most recently focused one).
    pub focused: u32,
    pub tabs: *const FmTabInfo,
    pub tab_count: usize,
    /// The folder of the second list; empty when it is not shown.
    pub second_folder: FmStr,
}

/// Receives the windows; everything is borrowed for the call.
pub type FmWindowsSink = unsafe extern "C" fn(user: *mut c_void, windows: *const FmWindowInfo, count: usize);

/// filemar's theme: `0xAARRGGBB` colors so a plugin's icons and texts fit in.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FmTheme {
    pub size: usize,
    /// 1 for a dark theme.
    pub dark: u32,
    /// Window background (title bar, bars).
    pub window: u32,
    /// Background of the lists.
    pub content: u32,
    /// Background of the command and status bars.
    pub layer: u32,
    pub text: u32,
    pub text_secondary: u32,
    pub accent: u32,
    pub divider: u32,
    pub error: u32,
    pub warning: u32,
    pub success: u32,
}

/// The clipboard's text and files.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmClipboard {
    pub size: usize,
    /// Empty: no text.
    pub text: FmStr,
    /// Full paths; empty: no files.
    pub files: FmStrList,
    /// 1: the files were cut (pasting moves them).
    pub cut: u32,
}

/// Receives the clipboard; borrowed for the call.
pub type FmClipboardSink = unsafe extern "C" fn(user: *mut c_void, clipboard: *const FmClipboard);
