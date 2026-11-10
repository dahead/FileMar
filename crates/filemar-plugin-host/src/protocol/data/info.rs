//! Queries a plugin asks filemar and their replies: lists, windows and tabs, the clipboard.

use serde::{Deserialize, Serialize};

/// What a plugin asks filemar (answered by a [`Reply`]).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Query {
    /// `PANE_ACTIVE` or `PANE_SECOND` of the window the user works in (until work package 5 resolves every
    /// `FmListRef`).
    List(u32),
    Windows,
    Clipboard,
}

/// filemar's answer to a [`Query`].
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Reply {
    List(ListInfo),
    Windows(Vec<WindowInfo>),
    Clipboard(Clipboard),
    /// Not available (no such list, the clipboard cannot be read).
    Failed,
}

/// See `filemar_plugin_api::abi::FmItem`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Item {
    pub name: String,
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
