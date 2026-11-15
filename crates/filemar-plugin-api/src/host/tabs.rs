//! [`Host`]'s tab, list and window actions: one call per purpose.

use super::{Error, Host, ListColumn, ListRef, View, check};
use crate::abi::{self, FmStr};

/// [`Host::window_action`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum WindowAction {
    Focus = abi::WINDOW_FOCUS,
    Close = abi::WINDOW_CLOSE,
}

impl Host {
    /// Makes the tab its window's active tab. This and the calls below block until filemar answered.
    pub fn tab_activate(&self, tab: &ListRef<'_>) -> Result<(), Error> {
        // SAFETY: valid table; the reference lives for the call.
        check(unsafe { (self.api.tab_activate)(self.api.host, &tab.raw()) })
    }

    /// Closes the tab (also a pinned one).
    pub fn tab_close(&self, tab: &ListRef<'_>) -> Result<(), Error> {
        // SAFETY: as `tab_activate`.
        check(unsafe { (self.api.tab_close)(self.api.host, &tab.raw()) })
    }

    /// Pins or unpins the tab.
    pub fn tab_pin(&self, tab: &ListRef<'_>, pinned: bool) -> Result<(), Error> {
        // SAFETY: as `tab_activate`.
        check(unsafe { (self.api.tab_pin)(self.api.host, &tab.raw(), u32::from(pinned)) })
    }

    /// Moves the tab into a group of its window ([`crate::TabInfo::group_id`]); `None`: takes it out of its
    /// group.
    pub fn tab_group(&self, tab: &ListRef<'_>, group: Option<u64>) -> Result<(), Error> {
        // SAFETY: as `tab_activate`.
        check(unsafe { (self.api.tab_group)(self.api.host, &tab.raw(), group.unwrap_or(0)) })
    }

    /// Puts the tab into a new group named `name` and returns the group's id.
    pub fn tab_group_new(&self, tab: &ListRef<'_>, name: &str) -> Result<u64, Error> {
        let mut group = 0;
        // SAFETY: valid table; the reference, the string and `group` live for the call.
        check(unsafe { (self.api.tab_group_new)(self.api.host, &tab.raw(), FmStr::new(name), &mut group) })?;
        Ok(group)
    }

    /// Renames the group `group` of `window` (`None`: the window the user works in).
    pub fn group_rename(&self, window: Option<&str>, group: u64, name: &str) -> Result<(), Error> {
        let window = FmStr::new(window.unwrap_or(""));
        // SAFETY: valid table; the strings are borrowed for the call.
        check(unsafe { (self.api.group_rename)(self.api.host, window, group, FmStr::new(name)) })
    }

    /// Sets the list's view.
    pub fn list_set_view(&self, list: &ListRef<'_>, view: View) -> Result<(), Error> {
        // SAFETY: as `tab_activate`.
        check(unsafe { (self.api.list_set_view)(self.api.host, &list.raw(), view as u32) })
    }

    /// Sorts the list by a column.
    pub fn list_set_sort(&self, list: &ListRef<'_>, column: ListColumn<'_>, descending: bool) -> Result<(), Error> {
        let (by, order) = (column.text(), if descending { abi::SORT_DESCENDING } else { abi::SORT_ASCENDING });
        // SAFETY: valid table; the reference and the string live for the call.
        check(unsafe { (self.api.list_set_sort)(self.api.host, &list.raw(), FmStr::new(&by), order) })
    }

    /// Groups the list by a column; `None`: no grouping. The list keeps it, whatever filemar's grouping setting
    /// says.
    pub fn list_set_grouping(&self, list: &ListRef<'_>, column: Option<ListColumn<'_>>) -> Result<(), Error> {
        let by = column.map(|c| c.text()).unwrap_or_default();
        // SAFETY: as `list_set_sort`.
        check(unsafe { (self.api.list_set_grouping)(self.api.host, &list.raw(), FmStr::new(&by)) })
    }

    /// Sets the list's quick filter; empty: clears it.
    pub fn list_set_filter(&self, list: &ListRef<'_>, filter: &str) -> Result<(), Error> {
        // SAFETY: as `list_set_sort`.
        check(unsafe { (self.api.list_set_filter)(self.api.host, &list.raw(), FmStr::new(filter)) })
    }

    /// Focuses or closes `window` (`None`: the window the user works in). Blocks.
    pub fn window_action(&self, window: Option<&str>, action: WindowAction) -> Result<(), Error> {
        // SAFETY: valid table; the string is borrowed for the call.
        check(unsafe { (self.api.window_action)(self.api.host, FmStr::new(window.unwrap_or("")), action as u32) })
    }
}
