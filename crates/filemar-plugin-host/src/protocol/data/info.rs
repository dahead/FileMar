//! What filemar answers a plugin's queries with: lists, selections, windows and tabs, the clipboard, commands and
//! the trash.

use serde::{Deserialize, Serialize};

/// See `filemar_plugin_api::abi::FmItem`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    /// Full real path (also in search results and virtual folders).
    pub path: String,
    /// Group name when the list is grouped; empty otherwise.
    pub group: String,
    pub size: u64,
    pub modified: i64,
    pub created: i64,
    pub flags: u32,
}

/// See `filemar_plugin_api::abi::FmListInfo`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ListInfo {
    pub window: String,
    pub tab: u64,
    /// `PANE_TAB` or `PANE_SECOND`.
    pub pane: u32,
    pub folder: String,
    pub items: Vec<Item>,
    pub selected: Vec<u32>,
    pub focused: Option<u32>,
}

/// See `filemar_plugin_api::abi::FmTabInfo`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TabInfo {
    pub id: u64,
    pub title: String,
    pub folder: String,
    pub group: String,
    pub active: bool,
    pub pinned: bool,
    /// 0: none.
    pub group_id: u64,
    /// `VIEW_*`.
    pub view: u32,
    /// `TAB_KIND_*`.
    pub kind: u32,
}

/// See `filemar_plugin_api::abi::FmWindowInfo`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct WindowInfo {
    pub id: String,
    pub focused: bool,
    pub tabs: Vec<TabInfo>,
    pub second_folder: String,
}

/// See `filemar_plugin_api::abi::FmClipboard`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Clipboard {
    pub text: String,
    pub files: Vec<String>,
    pub cut: bool,
}

/// See `filemar_plugin_api::abi::FmSelectionInfo`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SelectionInfo {
    pub window: String,
    pub tab: u64,
    /// `PANE_TAB` or `PANE_SECOND`.
    pub pane: u32,
    pub folder: String,
    pub paths: Vec<String>,
    /// Empty: none.
    pub focused: String,
    pub active: bool,
}

/// See `filemar_plugin_api::abi::FmCommandInfo`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommandInfo {
    pub id: String,
    pub title: String,
    pub shortcut: String,
    pub enabled: bool,
}

/// See `filemar_plugin_api::abi::FmTrashItem`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrashItem {
    /// The platform's id as text (`Platform::trash_id_text`).
    pub id: String,
    pub original_path: String,
    pub deleted: i64,
    pub size: u64,
    pub directory: bool,
}

/// The state of a list that shows nodes; see `filemar_plugin_api::abi::FmNodeListInfo`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct NodeListInfo {
    pub window: String,
    pub tab: u64,
    /// `PANE_TAB` or `PANE_SECOND`.
    pub pane: u32,
    /// The path of the container whose children the list shows.
    pub container: String,
    /// The id of the plugin the nodes are of.
    pub plugin: String,
    /// The ids of that plugin's fields the nodes' values follow.
    pub fields: Vec<String>,
    /// The shown nodes, in the shown order.
    pub nodes: super::NodeList,
    pub selected: Vec<u32>,
    pub focused: Option<u32>,
}
