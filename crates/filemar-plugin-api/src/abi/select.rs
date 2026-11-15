//! Selection: selecting items of any list, and reading the selection of one list
//! ([`super::FmHostApi::get_selection`]) or of every list ([`super::FmHostApi::get_selections`]).
//!
//! Each way of selecting is a call of its own in [`super::FmHostApi`]: `select_items` names the items
//! ([`FmSelectItems`]), `select_pattern` matches their names ([`FmSelectPattern`]), `select_all`, `select_none`
//! and `select_invert` take a list only. They block until filemar answered and report the real outcome:
//! `NOT_FOUND` when the list does not exist or shows another folder than the call asks for, else `OK` with the
//! number of matched items. While the list is loading, for example right after `navigate`, filemar answers once
//! the load is done – a plugin can call `navigate` and then select without polling.

use super::{FmListRef, FmStr, FmStrList};
use std::ffi::c_void;

/// [`FmSelectItems::mode`], [`FmSelectPattern::mode`]: the matched items become the selection.
pub const SELECT_REPLACE: u32 = 0;
/// The matched items are added to the selection.
pub const SELECT_ADD: u32 = 1;
/// The matched items are removed from the selection.
pub const SELECT_REMOVE: u32 = 2;
/// Each matched item is selected when it was not, and deselected when it was.
pub const SELECT_TOGGLE: u32 = 3;

/// `select_items`: selects the items of a list that `paths` name.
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

/// `select_pattern`: selects the items of a list whose names match a pattern.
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
