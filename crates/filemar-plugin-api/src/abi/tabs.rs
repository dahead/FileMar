//! Tabs and windows: activating, closing, pinning and grouping tabs, a list's view, sort, grouping and quick
//! filter, and focusing or closing windows. These calls block until filemar answered and report the real outcome.
//!
//! In API 0.9 each is a call of its own in [`super::FmHostApi`] – `tab_activate`, `tab_close`, `tab_pin`,
//! `tab_group`, `tab_group_new`, `group_rename` for a tab, `list_set_view`, `list_set_sort`, `list_set_grouping`
//! and `list_set_filter` for a list. A plugin built for API 0.8 does all of them with
//! [`super::FmHostApi::tab_action`] and one [`FmTabAction`].

use super::{FmListRef, FmStr};

/// [`FmTabAction::kind`]: make the tab its window's active tab.
pub const TAB_ACTIVATE: u32 = 1;
/// Close the tab (also a pinned one).
pub const TAB_CLOSE: u32 = 2;
/// Pin the tab.
pub const TAB_PIN: u32 = 3;
/// Unpin the tab.
pub const TAB_UNPIN: u32 = 4;
/// Move the tab into the group `group` of its window.
pub const TAB_TO_GROUP: u32 = 5;
/// Put the tab into a new group named `text`; `tab_action` returns the new group's id.
pub const TAB_NEW_GROUP: u32 = 6;
/// Take the tab out of its group.
pub const TAB_UNGROUP: u32 = 7;
/// Rename the group `group` (of the tab's window) to `text`.
pub const TAB_RENAME_GROUP: u32 = 8;
/// Set the list's view to `value` (`VIEW_*`, not `VIEW_DEFAULT`).
pub const TAB_SET_VIEW: u32 = 9;
/// Sort the list by the column `text` (see [`super::COLUMN_PLUGIN_PREFIX`]) in the direction `value`
/// (`SORT_*`).
pub const TAB_SET_SORT: u32 = 10;
/// Group the list by the column `text` (see [`super::COLUMN_PLUGIN_PREFIX`]); empty: no grouping. The list keeps
/// it until the plugin or the user changes it; filemar's grouping setting no longer applies to that list.
pub const TAB_SET_GROUP_BY: u32 = 11;
/// Set the list's quick filter (filter box) to `text`; empty: clears it.
pub const TAB_SET_FILTER: u32 = 12;

/// An action of a plugin built for API 0.8 on a tab or on one of its lists
/// ([`super::FmHostApi::tab_action`]). The view, sort, grouping and
/// filter actions change the list `list` names (its `pane`); the others its tab.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmTabAction {
    pub size: usize,
    /// The tab (and list).
    pub list: FmListRef,
    /// `TAB_*`.
    pub kind: u32,
    /// [`TAB_TO_GROUP`], [`TAB_RENAME_GROUP`]: the group's id ([`super::FmTabInfo::group_id`]).
    pub group: u64,
    /// A group's name, the filter text, or a sort / group column.
    pub text: FmStr,
    /// [`TAB_SET_VIEW`]: `VIEW_*`; [`TAB_SET_SORT`]: `SORT_*`.
    pub value: u32,
}

/// [`super::FmHostApi::window_action`]: bring the window to the front and focus it.
pub const WINDOW_FOCUS: u32 = 1;
/// Close the window (as its close button: filemar may ask first, e.g. while operations run).
pub const WINDOW_CLOSE: u32 = 2;
