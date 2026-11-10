//! Addressing (API 0.5): which window, tab and list a call means ([`FmListRef`]), and the views of a list.

use super::FmStr;

/// [`FmListRef::pane`]: the list that has the focus in the tab's window: the tab's own list, or the second list
/// when that one is focused. For a tab other than the window's active one it is that tab's own list.
pub const PANE_ACTIVE: u32 = 0;
/// The tab's own list (the left one in dual pane).
pub const PANE_TAB: u32 = 1;
/// The window's second list (dual pane); `NOT_FOUND` when it is not shown.
pub const PANE_SECOND: u32 = 2;

/// Which list a call means. All zero (with `size` set) is the focused list of the window the user works in.
///
/// Tab ids are unique within the filemar process and never 0 ([`super::FmTabInfo::id`]). The second list belongs
/// to its window, not to a tab: with [`PANE_SECOND`] `tab` only selects the window (0: the window of `window`).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmListRef {
    pub size: usize,
    /// Window id ([`super::FmWindowInfo::id`]); empty: the window the user works in (or the window of `tab`).
    pub window: FmStr,
    /// Tab id; 0: the window's active tab.
    pub tab: u64,
    /// `PANE_*`.
    pub pane: u32,
}

impl FmListRef {
    /// The focused list of the window the user works in.
    pub const ACTIVE: FmListRef =
        FmListRef { size: size_of::<FmListRef>(), window: FmStr::EMPTY, tab: 0, pane: PANE_ACTIVE };
}

/// [`super::FmTabInfo::view`], [`super::FmTabAction::value`], [`super::FmVirtualFolder::view`]: unchanged / not
/// set (only where the docs allow it).
pub const VIEW_DEFAULT: u32 = 0;
/// The details view (columns).
pub const VIEW_DETAILS: u32 = 1;
/// The list view (names in columns).
pub const VIEW_LIST: u32 = 2;
/// Tiles (icon, name and details side by side).
pub const VIEW_TILES: u32 = 3;
/// Medium icons.
pub const VIEW_MEDIUM_ICONS: u32 = 4;
/// Large icons.
pub const VIEW_LARGE_ICONS: u32 = 5;

/// [`super::FmTabAction::value`] of `TAB_SET_SORT`, [`super::FmVirtualFolder::sort_order`]: A to Z, oldest and
/// smallest first.
pub const SORT_ASCENDING: u32 = 0;
/// Z to A, newest and largest first.
pub const SORT_DESCENDING: u32 = 1;

/// Sort and group columns are named by text ([`super::FmTabAction::text`], [`super::FmVirtualFolder::sort`]):
/// `"name"`, `"modified"`, `"type"`, `"size"`, `"created"`, `"accessed"`, `"changed"` (sorting; grouping takes all
/// but `"name"`), or this prefix and the id of one of the calling plugin's columns (`"plugin:hash"`, a column with
/// `COLUMN_SORT` / `COLUMN_GROUP`). Another plugin's column is `NOT_FOUND`.
pub const COLUMN_PLUGIN_PREFIX: &str = "plugin:";
