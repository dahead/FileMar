//! Selection: selecting items of any list, and reading the selection of one list
//! ([`super::FmHostApi::get_selection`]) or of every list ([`super::FmHostApi::get_selections`]).
//!
//! In API 0.9 each way of selecting is a call of its own in [`super::FmHostApi`]: `select_items` names the items
//! ([`FmSelectItems`]), `select_pattern` matches their names ([`FmSelectPattern`]), `select_all`, `select_none`
//! and `select_invert` take a list only. They block until filemar answered and report the real outcome:
//! `NOT_FOUND` when the list does not exist or shows another folder than the call asks for, else `OK` with the
//! number of matched items. While the list is loading, for example right after `navigate`, filemar answers once
//! the load is done – a plugin can call `navigate` and then select without polling.
//!
//! A plugin built for API 0.8 selects with [`super::FmHostApi::select`] and one [`FmSelect`].

use super::{FmListRef, FmStr, FmStrList};
use std::ffi::c_void;

/// [`FmSelect::mode`]: the matched items become the selection.
pub const SELECT_REPLACE: u32 = 0;
/// The matched items are added to the selection.
pub const SELECT_ADD: u32 = 1;
/// The matched items are removed from the selection.
pub const SELECT_REMOVE: u32 = 2;
/// Each matched item is selected when it was not, and deselected when it was.
pub const SELECT_TOGGLE: u32 = 3;

/// [`FmSelect::what`]: the items with the full paths in `paths`.
pub const SELECT_PATHS: u32 = 0;
/// Every item the list shows (after filters).
pub const SELECT_ALL: u32 = 1;
/// Nothing: clears the selection (`mode` is ignored).
pub const SELECT_NONE: u32 = 2;
/// Inverts the selection (`mode` is ignored).
pub const SELECT_INVERT: u32 = 3;
/// The items whose names match `pattern`.
pub const SELECT_PATTERN: u32 = 4;

/// `select_items` (API 0.9): selects the items of a list that `paths` name.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmSelectItems {
    pub size: usize,
    pub list: FmListRef,
    /// What the list must show (a folder's path, or the path of a container of nodes); empty: whatever it shows.
    pub folder: FmStr,
    /// `SELECT_REPLACE`, `SELECT_ADD`, `SELECT_REMOVE` or `SELECT_TOGGLE`.
    pub mode: u32,
    /// The items: full paths of files and folders, paths of nodes. Those the list does not show are ignored.
    pub paths: FmStrList,
    /// The path of the item to focus and scroll to; empty: the focus stays (with `SELECT_REPLACE`: the first
    /// matched item).
    pub focus: FmStr,
}

/// `select_pattern` (API 0.9): selects the items of a list whose names match a pattern.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmSelectPattern {
    pub size: usize,
    pub list: FmListRef,
    /// What the list must show; empty: whatever it shows.
    pub folder: FmStr,
    /// `SELECT_REPLACE`, `SELECT_ADD`, `SELECT_REMOVE` or `SELECT_TOGGLE`.
    pub mode: u32,
    /// Wildcard patterns separated by `;` (`"*.jpg;*.png"`), compared like filemar's filters; not empty.
    pub pattern: FmStr,
}

/// Selects items of a list for a plugin built for API 0.8 ([`super::FmHostApi::select`]).
///
/// The call blocks until filemar answered and reports the real outcome: `NOT_FOUND` when the list does not exist,
/// or `folder` is set and the list shows (or is navigating to) another folder; `OK` with the number of matched
/// items otherwise (paths that are not in the list are ignored). While the list is loading, for example right after
/// `navigate`, filemar answers once the load is done – a plugin can call `navigate` and then `select` without
/// polling.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmSelect {
    pub size: usize,
    pub list: FmListRef,
    /// The folder the list must show (a path or a virtual folder's path); empty: whatever it shows.
    pub folder: FmStr,
    /// `SELECT_REPLACE`, `SELECT_ADD`, `SELECT_REMOVE`, `SELECT_TOGGLE`.
    pub mode: u32,
    /// `SELECT_PATHS`, `SELECT_ALL`, `SELECT_NONE`, `SELECT_INVERT`, `SELECT_PATTERN`.
    pub what: u32,
    /// [`SELECT_PATHS`]: full paths (also in virtual folders and search results, where names are ambiguous).
    pub paths: FmStrList,
    /// [`SELECT_PATTERN`]: wildcard patterns separated by `;` (`"*.jpg;*.png"`), compared like filemar's filters.
    pub pattern: FmStr,
    /// Full path of the item to focus and scroll to; empty: the focus stays (with `SELECT_REPLACE`: the first
    /// matched item).
    pub focus: FmStr,
}

/// The selection of one list.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmSelectionInfo {
    pub size: usize,
    /// Id of the window.
    pub window: FmStr,
    /// Id of the tab; for the second list its window's active tab.
    pub tab: u64,
    /// [`super::PANE_TAB`] or [`super::PANE_SECOND`].
    pub pane: u32,
    /// The list's folder (a path or a virtual folder's path).
    pub folder: FmStr,
    /// Full paths of the selected items, in the shown order.
    pub paths: FmStrList,
    /// Full path of the focused item; empty: none.
    pub focused: FmStr,
    /// 1 for the list that has the focus in the window the user works in.
    pub active: u32,
}

/// Receives selections: one for `get_selection`, one per list (every tab of every window, and every shown second
/// list) for `get_selections`. Everything is borrowed for the call.
pub type FmSelectionsSink = unsafe extern "C" fn(user: *mut c_void, selections: *const FmSelectionInfo, count: usize);
