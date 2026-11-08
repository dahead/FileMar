//! SDK types of API 0.3's information and actions: lists, windows, the theme, the clipboard, navigation and file
//! operations.

use crate::abi;

/// One item of a list; see [`crate::abi::FmItem`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    pub size: u64,
    /// Seconds since the Unix epoch.
    pub modified: i64,
    /// Seconds since the Unix epoch; 0: not recorded.
    pub created: i64,
    /// `ITEM_*` flags of [`crate::abi`].
    pub flags: u32,
}

impl Item {
    pub fn is_dir(&self) -> bool {
        self.flags & abi::ITEM_DIRECTORY != 0
    }

    pub fn is_link(&self) -> bool {
        self.flags & abi::ITEM_LINK != 0
    }

    pub fn is_hidden(&self) -> bool {
        self.flags & abi::ITEM_HIDDEN != 0
    }
}

/// Which list [`crate::Host::list`] asks for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum Which {
    #[default]
    Active = abi::LIST_ACTIVE,
    Second = abi::LIST_SECOND,
}

/// The state of a list; see [`crate::abi::FmListInfo`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListInfo {
    pub window: String,
    pub tab: u64,
    pub folder: String,
    /// In the shown order.
    pub items: Vec<Item>,
    /// Indexes into `items`.
    pub selected: Vec<usize>,
    pub focused: Option<usize>,
}

/// A tab; see [`crate::abi::FmTabInfo`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TabInfo {
    pub id: u64,
    pub title: String,
    pub folder: String,
    pub group: String,
    pub active: bool,
}

/// A window; see [`crate::abi::FmWindowInfo`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowInfo {
    pub id: String,
    /// The window the user works in.
    pub focused: bool,
    pub tabs: Vec<TabInfo>,
    /// Folder of the second list, if shown.
    pub second_folder: Option<String>,
}

/// The theme's colors as `0xAARRGGBB`; see [`crate::abi::FmTheme`].
pub type Theme = abi::FmTheme;

/// The clipboard's contents; see [`crate::abi::FmClipboard`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Clipboard {
    pub text: Option<String>,
    pub files: Vec<String>,
    pub cut: bool,
}

/// Where [`crate::Host::navigate`] shows a folder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum NavTarget {
    #[default]
    Current = abi::NAV_CURRENT,
    NewTab = abi::NAV_NEW_TAB,
    NewWindow = abi::NAV_NEW_WINDOW,
    Second = abi::NAV_SECOND,
}

/// A file operation run by filemar's engine; see [`crate::abi::FmFileOperation`].
#[derive(Clone, Copy, Debug)]
pub enum FileOperation<'a> {
    Copy { sources: &'a [&'a str], target: &'a str },
    Move { sources: &'a [&'a str], target: &'a str },
    Trash { sources: &'a [&'a str] },
    Delete { sources: &'a [&'a str] },
    Rename { source: &'a str, name: &'a str },
}

/// Levels of [`crate::Host::notify`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    #[default]
    Info,
    Warning,
    Error,
}
