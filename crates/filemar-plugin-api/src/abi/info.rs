//! What a plugin can learn about filemar: the items and selection of a list, the windows and their tabs, the
//! theme's colors and the clipboard. Lists and windows are asked of filemar (the call blocks until it answered);
//! the theme is known to the host and returned at once.

use super::{FmStr, FmStrList};
use std::ffi::c_void;

/// [`FmItem::flags`]: a folder.
pub const ITEM_DIRECTORY: u32 = 1 << 0;
/// A symbolic link or junction.
pub const ITEM_LINK: u32 = 1 << 1;
pub const ITEM_HIDDEN: u32 = 1 << 2;
pub const ITEM_READONLY: u32 = 1 << 3;
pub const ITEM_SYSTEM: u32 = 1 << 4;

/// One item of a list.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmItem {
    /// The item's name (not its path).
    pub name: FmStr,
    /// Size in bytes (0 for folders whose size was not calculated).
    pub size: u64,
    /// Last write time, seconds since the Unix epoch.
    pub modified: i64,
    /// Creation time, seconds since the Unix epoch; 0: not recorded by the file system.
    pub created: i64,
    /// `ITEM_*`.
    pub flags: u32,
}

/// `get_list`: the active list of the window the user works in.
pub const LIST_ACTIVE: u32 = 0;
/// `get_list`: the second list of that window (dual pane); fails when it is not shown.
pub const LIST_SECOND: u32 = 1;

/// The state of a list: its folder, the items it shows (in the shown order, after filters), the selection and the
/// focused item.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmListInfo {
    pub size: usize,
    /// Id of the window.
    pub window: FmStr,
    /// Id of the tab (0 for the second list).
    pub tab: u64,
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

/// A tab of a window.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmTabInfo {
    pub id: u64,
    pub title: FmStr,
    /// The folder it shows; empty for a shell tab.
    pub folder: FmStr,
    /// The name of its tab group; empty: none.
    pub group: FmStr,
    /// 1 for the window's active tab.
    pub active: u32,
}

/// A window of filemar.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmWindowInfo {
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
