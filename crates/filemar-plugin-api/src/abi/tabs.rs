//! Tabs and windows: activating, closing, pinning and grouping tabs, a list's view, sort, grouping and quick
//! filter, and focusing or closing windows. These calls block until filemar answered and report the real outcome.
//!
//! Each is a call of its own in [`super::FmHostApi`] – `tab_activate`, `tab_close`, `tab_pin`, `tab_group`,
//! `tab_group_new`, `group_rename` for a tab, `list_set_view`, `list_set_sort`, `list_set_grouping` and
//! `list_set_filter` for a list. A list keeps a grouping a plugin set until the plugin or the user changes it;
//! filemar's grouping setting no longer applies to that list.

/// [`super::FmHostApi::window_action`]: bring the window to the front and focus it.
pub const WINDOW_FOCUS: u32 = 1;
/// Close the window (as its close button: filemar may ask first, e.g. while operations run).
pub const WINDOW_CLOSE: u32 = 2;
