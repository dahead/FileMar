//! SDK types of API 0.5's addressing: which list a call means ([`ListRef`]), list views and the columns a list can be
//! sorted or grouped by.

use crate::abi::{self, FmListRef, FmStr};

/// Which list of a tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum Pane {
    /// The list that has the focus in the tab's window.
    #[default]
    Active = abi::PANE_ACTIVE,
    /// The tab's own list.
    Tab = abi::PANE_TAB,
    /// The window's second list (dual pane).
    Second = abi::PANE_SECOND,
}

impl Pane {
    pub(crate) fn from_raw(pane: u32) -> Pane {
        match pane {
            abi::PANE_SECOND => Pane::Second,
            abi::PANE_TAB => Pane::Tab,
            _ => Pane::Active,
        }
    }
}

/// Which list a call means; see [`crate::abi::FmListRef`]. The default is the focused list of the window the user
/// works in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ListRef<'a> {
    /// Window id ([`crate::WindowInfo::id`]); empty: the window the user works in (or the window of `tab`).
    pub window: &'a str,
    /// Tab id ([`crate::TabInfo::id`]); 0: the window's active tab.
    pub tab: u64,
    pub pane: Pane,
}

impl<'a> ListRef<'a> {
    /// The focused list of the window the user works in.
    pub const ACTIVE: ListRef<'static> = ListRef { window: "", tab: 0, pane: Pane::Active };

    /// The own list of the tab `id`.
    pub const fn tab(id: u64) -> ListRef<'static> {
        ListRef { window: "", tab: id, pane: Pane::Tab }
    }

    /// The second list of `window` (empty: the window the user works in).
    pub const fn second(window: &'a str) -> ListRef<'a> {
        ListRef { window, tab: 0, pane: Pane::Second }
    }

    /// The raw reference; borrows `self.window`.
    pub(crate) fn raw(&self) -> FmListRef {
        FmListRef {
            size: size_of::<FmListRef>(),
            window: FmStr::new(self.window),
            tab: self.tab,
            pane: self.pane as u32,
        }
    }
}

/// The view of a list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum View {
    #[default]
    Details = abi::VIEW_DETAILS,
    List = abi::VIEW_LIST,
    Tiles = abi::VIEW_TILES,
    MediumIcons = abi::VIEW_MEDIUM_ICONS,
    LargeIcons = abi::VIEW_LARGE_ICONS,
}

impl View {
    /// `None` for `VIEW_DEFAULT` and unknown values.
    pub(crate) fn from_raw(view: u32) -> Option<View> {
        Some(match view {
            abi::VIEW_DETAILS => View::Details,
            abi::VIEW_LIST => View::List,
            abi::VIEW_TILES => View::Tiles,
            abi::VIEW_MEDIUM_ICONS => View::MediumIcons,
            abi::VIEW_LARGE_ICONS => View::LargeIcons,
            _ => return None,
        })
    }
}

/// A column a list can be sorted or grouped by (grouping: every one but [`ListColumn::Name`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ListColumn<'a> {
    Name,
    Modified,
    Type,
    Size,
    Created,
    Accessed,
    Changed,
    /// One of the calling plugin's columns (its id), registered with `sort` / `group`.
    Plugin(&'a str),
}

impl ListColumn<'_> {
    /// The column as the ABI names it (`"size"`, `"plugin:hash"`).
    pub fn text(&self) -> String {
        match self {
            ListColumn::Name => "name".into(),
            ListColumn::Modified => "modified".into(),
            ListColumn::Type => "type".into(),
            ListColumn::Size => "size".into(),
            ListColumn::Created => "created".into(),
            ListColumn::Accessed => "accessed".into(),
            ListColumn::Changed => "changed".into(),
            ListColumn::Plugin(id) => format!("{}{id}", abi::COLUMN_PLUGIN_PREFIX),
        }
    }
}
