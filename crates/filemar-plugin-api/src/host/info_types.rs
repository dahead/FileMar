//! SDK types of the information and actions: lists, windows, the theme, the clipboard and navigation.

use crate::abi;
use crate::{Pane, View};

/// One item of a list; see [`crate::abi::FmItem`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    /// The full real path (API 0.5), also in search results and virtual folders.
    pub path: String,
    /// The item's group when the list is grouped; empty otherwise (API 0.5).
    pub group: String,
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

/// The state of a list; see [`crate::abi::FmListInfo`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListInfo {
    pub window: String,
    /// For the second list: its window's active tab.
    pub tab: u64,
    /// [`Pane::Tab`] or [`Pane::Second`].
    pub pane: Pane,
    pub folder: String,
    /// In the shown order.
    pub items: Vec<Item>,
    /// Indexes into `items`.
    pub selected: Vec<usize>,
    pub focused: Option<usize>,
}

/// What a tab shows; see [`crate::abi::FmTabInfo::kind`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum TabKind {
    /// A folder (also an archive, a search or a drive list).
    #[default]
    Folder,
    /// A terminal.
    Terminal,
    /// A virtual folder (`trash:`, a plugin's virtual folder).
    Virtual,
    /// A file in a plugin's viewer (API 0.7); the tab's folder is the file's path.
    File,
}

impl TabKind {
    pub(crate) fn from_raw(kind: u32) -> TabKind {
        match kind {
            abi::TAB_KIND_TERMINAL => TabKind::Terminal,
            abi::TAB_KIND_VIRTUAL => TabKind::Virtual,
            abi::TAB_KIND_FILE => TabKind::File,
            _ => TabKind::Folder,
        }
    }
}

/// A tab; see [`crate::abi::FmTabInfo`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TabInfo {
    pub id: u64,
    pub title: String,
    pub folder: String,
    /// The name of its group; empty: none.
    pub group: String,
    pub active: bool,
    /// API 0.5 from here.
    pub pinned: bool,
    /// Id of its group (for [`crate::TabAction`]); 0: none.
    pub group_id: u64,
    /// The view of its list (`None`: unknown).
    pub view: Option<View>,
    pub kind: TabKind,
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

/// Levels of [`crate::Host::notify`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    #[default]
    Info,
    Warning,
    Error,
}

/// The state of a list that shows nodes ([`crate::Host::node_list`]); see [`crate::abi::FmNodeListInfo`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NodeListInfo {
    pub window: String,
    /// For the second list: its window's active tab.
    pub tab: u64,
    /// [`Pane::Tab`] or [`Pane::Second`].
    pub pane: Pane,
    /// The path of the container whose children the list shows.
    pub container: String,
    /// The id of the plugin the nodes are of: the ids of node types and fields are that plugin's.
    pub plugin: String,
    /// The ids of the fields the nodes' values follow.
    pub fields: Vec<String>,
    /// The shown nodes, in the shown order.
    pub nodes: Vec<crate::Node>,
    /// Indexes into `nodes`.
    pub selected: Vec<usize>,
    pub focused: Option<usize>,
}

impl Level {
    /// The level as the ABI takes it (`LOG_*`).
    pub(crate) fn raw(self) -> u32 {
        match self {
            Level::Info => crate::abi::LOG_INFO,
            Level::Warning => crate::abi::LOG_WARN,
            Level::Error => crate::abi::LOG_ERROR,
        }
    }
}
