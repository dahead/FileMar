//! SDK types of the UI contributions: buttons, toolbars, the menus of the menu bar, status bar items, and the id of a
//! dialog.

use crate::abi;

/// A button that runs a command; see [`crate::abi::FmButton`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Button<'a> {
    pub id: &'a str,
    /// Id of one of the plugin's commands; empty: the button only opens its drop-down (`menu`).
    pub command: &'a str,
    /// Id of one of the plugin's toolbars; empty: the command bar.
    pub toolbar: &'a str,
    /// Id of one of the plugin's icons; empty: label only.
    pub icon: &'a str,
    /// Text on the button; empty: none (or the command's title without an icon).
    pub label: &'a str,
    /// Id of one of the plugin's menus ([`crate::Host::register_menu`]): the button's drop-down; empty: none.
    pub menu: &'a str,
}

/// A toolbar of the plugin's own; see [`crate::abi::FmToolbar`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Toolbar<'a> {
    pub id: &'a str,
    pub title: &'a str,
}

/// The menus of the menu bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum MenuBarMenu {
    File = abi::MENUBAR_FILE,
    Edit = abi::MENUBAR_EDIT,
    View = abi::MENUBAR_VIEW,
    Go = abi::MENUBAR_GO,
    Tabs = abi::MENUBAR_TABS,
    Favorites = abi::MENUBAR_FAVORITES,
    #[default]
    Tools = abi::MENUBAR_TOOLS,
    Help = abi::MENUBAR_HELP,
}

/// A status bar item; see [`crate::abi::FmStatusItem`].
#[derive(Clone, Copy, Debug, Default)]
pub struct StatusItem<'a> {
    pub id: &'a str,
    pub text: &'a str,
    pub tooltip: &'a str,
    /// Id of one of the plugin's icons; empty: none.
    pub icon: &'a str,
    /// Command run on a click; empty: none.
    pub command: &'a str,
}

/// Id of a dialog shown with [`crate::Host::show_form`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DialogId(pub u64);
