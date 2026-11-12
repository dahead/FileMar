//! General actions (API 0.5): filemar's commands, searching, Properties and Open with, terminals, favorites and the
//! preview.

use super::{FmListRef, FmStr};
use std::ffi::c_void;

/// One of filemar's built-in commands ([`super::FmHostApi::get_commands`]); its `id` is what
/// [`super::FmHostApi::run_command`] takes.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCommandInfo {
    pub size: usize,
    /// Stable id (`"NewTab"`, `"View(Details)"`).
    pub id: FmStr,
    /// Title in filemar's language, as in the command palette.
    pub title: FmStr,
    /// Shortcut in effect (the user's or the default) in GPUI's keystroke notation; empty: none.
    pub shortcut: FmStr,
    /// 1 when the command can run now in the window the user works in.
    pub enabled: u32,
}

/// Receives filemar's commands; everything is borrowed for the call.
pub type FmCommandsSink = unsafe extern "C" fn(user: *mut c_void, commands: *const FmCommandInfo, count: usize);

/// [`FmSearch::scope`]: filter the shown folder by name (the filter box).
pub const SEARCH_FOLDER: u32 = 0;
/// Find items by name in the folder and all its subfolders.
pub const SEARCH_SUBFOLDERS: u32 = 1;
/// Find files containing the text in the folder and all its subfolders.
pub const SEARCH_CONTENTS: u32 = 2;

/// Starts a search ([`super::FmHostApi::start_search`]): the list shows `folder`, then searches it like the
/// search box does. The results are a list like any other: read them with `get_list`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmSearch {
    pub size: usize,
    pub list: FmListRef,
    /// The folder to search; empty: the list's folder.
    pub folder: FmStr,
    /// What to search for (as typed into the search box); empty: ends a search.
    pub query: FmStr,
    /// `SEARCH_*`.
    pub scope: u32,
}

/// [`super::FmHostApi::open_terminal`]: a new terminal tab in the window the user works in.
pub const TERMINAL_TAB: u32 = 1;
/// The terminal panel below the list of that window.
pub const TERMINAL_PANEL: u32 = 2;
/// The system's terminal application.
pub const TERMINAL_EXTERNAL: u32 = 3;

/// [`super::FmHostApi::set_favorite`]: a folder in Favorites.
pub const FAVORITE_FOLDER: u32 = 1;
/// A file in Favorites.
pub const FAVORITE_FILE: u32 = 2;
/// A folder in the navigation pane's Pinned section (Windows: Explorer's Quick access).
pub const FAVORITE_PINNED: u32 = 3;

/// [`super::FmHostApi::show_preview`]: the Quick Look window of the window the user works in. It shows the file
/// until it is closed or the user moves the focus in the list.
pub const PREVIEW_QUICK_LOOK: u32 = 1;
/// The preview pane of that window (opened when it is hidden), until the user moves the focus in the list.
pub const PREVIEW_PANE: u32 = 2;
