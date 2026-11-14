//! Queries a plugin asks filemar – everything that blocks until filemar answered or reports filemar's real outcome –
//! and filemar's replies.

use super::{Clipboard, CommandInfo, ListInfo, NodeListInfo, SelectionInfo, TrashItem, WindowInfo};
use serde::{Deserialize, Serialize};

/// What a plugin asks filemar (answered by a [`Reply`]).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Query {
    /// The state of a list of files: [`Reply::List`]; `UNSUPPORTED` for a list that shows nodes.
    List(ListRef),
    /// The state of a list that shows nodes (API 0.9): [`Reply::Nodes`]; `UNSUPPORTED` for a list of files.
    Nodes(ListRef),
    /// [`Reply::Windows`].
    Windows,
    /// [`Reply::Clipboard`].
    Clipboard,
    /// The selection of one list: [`Reply::Selections`] with one entry.
    Selection(ListRef),
    /// The selections of every list: [`Reply::Selections`].
    Selections,
    /// filemar's built-in commands: [`Reply::Commands`].
    Commands,
    /// The items of the trash: [`Reply::Trash`].
    Trash,
    /// [`Reply::Status`] with the number of matched items; may be answered once the list's load is done.
    Select(Select),
    /// [`Reply::Status`] with a new group's id for `TAB_NEW_GROUP`.
    TabAction(TabAction),
    /// `kind`: `WINDOW_*`; empty `window`: the window the user works in.
    WindowAction { window: String, kind: u32 },
    /// One of filemar's commands by id, in `window` (empty: the window the user works in).
    RunCommand { window: String, id: String },
    /// Undoes the last step of `window`'s undo stack (empty: the window the user works in).
    Undo(String),
    /// Redoes the last undone step of the window.
    Redo(String),
    /// Cancels one of the asking plugin's file operations.
    CancelOperation(u64),
    /// Types `text` into the active terminal of the tab.
    TerminalSend { list: ListRef, text: String },
    /// `kind`: `FAVORITE_*`; `on`: add, else remove.
    Favorite { path: String, kind: u32, on: bool },
    /// The containers of the asking plugin whose children lists show or filemar holds: [`Reply::Paths`].
    HeldNodes,
    /// Up to `length` bytes from `offset` of what the node `path` (any plugin's) holds:
    /// [`Reply::Bytes`]. Answered as late as the node's plugin answers, unless the asking plugin drops it first
    /// (`FromHost::QueryDropped`).
    Read { path: String, offset: u64, length: u64 },
}

/// filemar's answer to a [`Query`].
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Reply {
    List(ListInfo),
    Nodes(Box<NodeListInfo>),
    Windows(Vec<WindowInfo>),
    Clipboard(Clipboard),
    Selections(Vec<SelectionInfo>),
    Commands(Vec<CommandInfo>),
    Trash(Vec<TrashItem>),
    Paths(Vec<String>),
    /// Bytes of a file; `end`: it ends with them.
    Bytes {
        bytes: super::Blob,
        end: bool,
    },
    /// The query failed, and why (for the asking plugin's log).
    Failed(String),
    /// The outcome (an `FmStatus` code: `NOT_FOUND` for no such list, tab or window, `UNSUPPORTED`, `FAILED`, …)
    /// and a value: the matched items of `Select`, the new group of `TAB_NEW_GROUP`, else 0. Answers every query
    /// that failed, and with `OK` the queries without data.
    Status(i32, u64),
}

impl Reply {
    /// [`Reply::Status`] `FAILED`.
    pub const FAILED: Reply = Reply::Status(filemar_plugin_api::abi::FmStatus::FAILED.0, 0);
    /// [`Reply::Status`] `UNSUPPORTED`.
    pub const UNSUPPORTED: Reply = Reply::Status(filemar_plugin_api::abi::FmStatus::UNSUPPORTED.0, 0);
    /// [`Reply::Status`] `NOT_FOUND`.
    pub const NOT_FOUND: Reply = Reply::Status(filemar_plugin_api::abi::FmStatus::NOT_FOUND.0, 0);
    /// [`Reply::Status`] `OK` with `value`.
    pub const fn ok(value: u64) -> Reply {
        Reply::Status(0, value)
    }
}

/// See `filemar_plugin_api::abi::FmListRef`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct ListRef {
    /// Empty: the window the user works in (or the window of `tab`).
    pub window: String,
    /// 0: the window's active tab.
    pub tab: u64,
    /// `PANE_*`.
    pub pane: u32,
}

/// See `filemar_plugin_api::abi::FmSelect`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Select {
    pub list: ListRef,
    /// Empty: whatever the list shows.
    pub folder: String,
    /// `SELECT_REPLACE` … `SELECT_TOGGLE`.
    pub mode: u32,
    /// `SELECT_PATHS` … `SELECT_PATTERN`.
    pub what: u32,
    pub paths: Vec<String>,
    pub pattern: String,
    /// Empty: the focus stays (with `SELECT_REPLACE`: the first matched item).
    pub focus: String,
}

/// See `filemar_plugin_api::abi::FmTabAction`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TabAction {
    pub list: ListRef,
    /// `TAB_*`.
    pub kind: u32,
    pub group: u64,
    pub text: String,
    pub value: u32,
}
