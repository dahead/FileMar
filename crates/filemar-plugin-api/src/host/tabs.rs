//! [`Host`]'s tab and window actions of API 0.5.

use super::{Error, Host, ListColumn, ListRef, View, check};
use crate::abi::{self, FmStatus, FmStr, FmTabAction};

/// An action on a tab or one of its lists; see [`crate::abi::FmTabAction`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabAction<'a> {
    Activate,
    Close,
    Pin,
    Unpin,
    /// Move the tab into a group of its window ([`crate::TabInfo::group_id`]).
    ToGroup(u64),
    /// Put the tab into a new group with this name.
    NewGroup(&'a str),
    Ungroup,
    RenameGroup {
        group: u64,
        name: &'a str,
    },
    SetView(View),
    SetSort {
        column: ListColumn<'a>,
        descending: bool,
    },
    /// Group by a column; `None`: no grouping. The list keeps it, whatever filemar's grouping setting says.
    SetGroupBy(Option<ListColumn<'a>>),
    /// Set the quick filter; empty: clear it.
    SetFilter(&'a str),
}

/// [`Host::window_action`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum WindowAction {
    Focus = abi::WINDOW_FOCUS,
    Close = abi::WINDOW_CLOSE,
}

impl TabAction<'_> {
    /// Calls `f` with the raw action for `list`; everything it points to lives for the call.
    pub(crate) fn with_raw<R>(&self, list: &ListRef<'_>, f: impl FnOnce(&FmTabAction) -> R) -> R {
        let (mut group, mut text, mut value) = (0, String::new(), 0);
        let kind = match *self {
            TabAction::Activate => abi::TAB_ACTIVATE,
            TabAction::Close => abi::TAB_CLOSE,
            TabAction::Pin => abi::TAB_PIN,
            TabAction::Unpin => abi::TAB_UNPIN,
            TabAction::ToGroup(g) => {
                group = g;
                abi::TAB_TO_GROUP
            }
            TabAction::NewGroup(name) => {
                text = name.to_owned();
                abi::TAB_NEW_GROUP
            }
            TabAction::Ungroup => abi::TAB_UNGROUP,
            TabAction::RenameGroup { group: g, name } => {
                (group, text) = (g, name.to_owned());
                abi::TAB_RENAME_GROUP
            }
            TabAction::SetView(view) => {
                value = view as u32;
                abi::TAB_SET_VIEW
            }
            TabAction::SetSort { column, descending } => {
                text = column.text();
                value = if descending { abi::SORT_DESCENDING } else { abi::SORT_ASCENDING };
                abi::TAB_SET_SORT
            }
            TabAction::SetGroupBy(column) => {
                text = column.map(|c| c.text()).unwrap_or_default();
                abi::TAB_SET_GROUP_BY
            }
            TabAction::SetFilter(filter) => {
                text = filter.to_owned();
                abi::TAB_SET_FILTER
            }
        };
        f(&FmTabAction {
            size: size_of::<FmTabAction>(),
            list: list.raw(),
            kind,
            group,
            text: FmStr::new(&text),
            value,
        })
    }
}

impl Host {
    /// An action on the tab (or its list) `list` names. Returns the new group's id for [`TabAction::NewGroup`],
    /// else 0. Blocks until filemar answered.
    pub fn tab_action(&self, list: &ListRef<'_>, action: &TabAction<'_>) -> Result<u64, Error> {
        let mut status = FmStatus::FAILED;
        // SAFETY: valid table; the raw action and `status` live for the call.
        let value = action.with_raw(list, |raw| unsafe { (self.api.tab_action)(self.api.host, raw, &mut status) });
        check(status).map(|()| value)
    }

    /// Focuses or closes `window` (`None`: the window the user works in). Blocks.
    pub fn window_action(&self, window: Option<&str>, action: WindowAction) -> Result<(), Error> {
        // SAFETY: valid table; the string is borrowed for the call.
        check(unsafe { (self.api.window_action)(self.api.host, FmStr::new(window.unwrap_or("")), action as u32) })
    }
}
