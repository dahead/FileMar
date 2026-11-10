//! What a plugin asks filemar to do, and its dialogs.

use serde::{Deserialize, Serialize};

use super::Clipboard;

/// See `filemar_plugin_api::abi::FmDialog`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Dialog {
    /// `DIALOG_*`.
    pub kind: u32,
    pub title: String,
    pub text: String,
    pub buttons: Vec<String>,
    pub value: String,
    pub placeholder: String,
    pub choices: Vec<String>,
    pub selected: u32,
    /// `true` for `LOG_ERROR` / `LOG_WARN`.
    pub error: bool,
}

/// Something a plugin asks filemar to do; nothing is answered directly (dialogs, operations and progress answer
/// with events).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum Action {
    /// `target`: `NAV_*`; `select`: an item name, may be empty.
    Navigate {
        path: String,
        target: u32,
        select: String,
    },
    /// `folder` empty: the active list.
    Select {
        folder: String,
        names: Vec<String>,
        focus: String,
    },
    /// Empty: the active list.
    Refresh(String),
    Open(String),
    SetClipboard(Clipboard),
    /// `kind`: `OP_*`.
    FileOperation {
        id: u64,
        kind: u32,
        sources: Vec<String>,
        target: String,
    },
    /// `level`: `LOG_*`.
    Notify {
        level: u32,
        title: String,
        text: String,
    },
    ProgressStart {
        id: u64,
        title: String,
        cancellable: bool,
    },
    /// `fraction` below 0: unknown; `text` empty: unchanged.
    ProgressUpdate {
        id: u64,
        fraction: f32,
        text: String,
    },
    ProgressEnd(u64),
    Dialog {
        id: u64,
        dialog: Dialog,
    },
    StatusItem {
        id: String,
        text: String,
        tooltip: String,
    },
    SetSetting {
        id: String,
        value: String,
    },
}
