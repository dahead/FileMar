//! What a plugin asks filemar to do, and its dialogs.

use serde::{Deserialize, Serialize};

use super::{Clipboard, ListRef};
use filemar_core::secret::Secret;

/// [`Dialog::kind`] of a dialog with controls (`filemar_plugin_api::abi::FmForm`); the kinds below it are the
/// `DIALOG_*` of the ABI.
pub const DIALOG_FORM: u32 = 5;

/// See `filemar_plugin_api::abi::FmDialog` and `FmForm`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Dialog {
    /// `DIALOG_*`, or [`DIALOG_FORM`].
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
    /// [`DIALOG_FORM`]: its controls.
    pub fields: Vec<FormField>,
    /// [`DIALOG_FORM`] with `FORM_KEEP_OPEN`.
    pub keep_open: bool,
}

/// A control of a dialog; see `filemar_plugin_api::abi::FmControl`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct FormField {
    pub id: String,
    /// `CONTROL_*`.
    pub kind: u32,
    pub required: bool,
    pub enabled: bool,
    /// `CONTROL_LIVE`: its changes go to the plugin.
    pub live: bool,
    pub label: String,
    /// Overwritten when dropped: it may be a password.
    pub value: Secret,
    pub placeholder: String,
    pub hint: String,
    /// `CONTROL_CHOICE`: `(value, label)`.
    pub choices: Vec<(String, String)>,
    /// `CONTROL_NUMBER`: the range (both 0: any).
    pub min: f64,
    pub max: f64,
}

/// Something a plugin asks filemar to do; nothing is answered directly (dialogs, operations and progress answer
/// with events).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum Action {
    /// `target`: `NAV_*`; `select`: an item's name, in a virtual file system its address; may be empty.
    Navigate {
        path: String,
        target: u32,
        select: String,
    },
    /// Empty: the active list.
    Refresh(String),
    Open(String),
    SetClipboard(Clipboard),
    FileOperation(FileOperation),
    /// `level`: `LOG_*`.
    Notify {
        level: u32,
        title: String,
        text: String,
    },
    /// `flags`: `PROGRESS_*`.
    ProgressStart {
        id: u64,
        title: String,
        flags: u32,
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
    /// What an open form shown with `keep_open` does: `state` `DIALOG_BUSY` / `DIALOG_ERROR` / `DIALOG_CLOSE`.
    DialogState {
        id: u64,
        state: u32,
        text: String,
    },
    /// The plugin's error for a field of an open form (empty: none).
    DialogFieldError {
        id: u64,
        field: String,
        text: String,
    },
    StatusItem {
        id: String,
        text: String,
        tooltip: String,
    },
    /// The drives of the kinds `drive_kinds` (`DRIVE_*`) are shown with the plugin's icon `icon`; 0: none.
    DriveIcon {
        icon: String,
        drive_kinds: u32,
    },
    SetSetting {
        id: String,
        value: String,
    },
    StartSearch(Search),
    /// Full paths.
    ShowProperties(Vec<String>),
    OpenWith(String),
    /// `folder` empty: the focused list's; `place`: `TERMINAL_*`.
    OpenTerminal {
        folder: String,
        place: u32,
    },
    /// `place`: `PREVIEW_*`.
    ShowPreview {
        path: String,
        place: u32,
    },
    /// The value of a control of the widget surface `surface` (API 0.9).
    SurfaceValue {
        surface: String,
        control: String,
        value: Secret,
    },
    /// A control of a widget surface turned on or off.
    SurfaceEnabled {
        surface: String,
        control: String,
        enabled: bool,
    },
    /// The plugin's error for a control of a widget surface (empty: none).
    SurfaceError {
        surface: String,
        control: String,
        text: String,
    },
    /// What a canvas surface shows in `window` (empty: every window).
    CanvasPresent {
        surface: String,
        window: String,
        list: Box<filemar_plugin_api::canvas::DisplayList>,
    },
    /// Moves and scales the items of a transform of the list shown in `window` (empty: every window).
    CanvasTransform {
        surface: String,
        window: String,
        transform: String,
        dx: f32,
        dy: f32,
        scale: f32,
    },
    /// An image of a canvas surface; `None`: removed.
    CanvasImage {
        surface: String,
        image: String,
        pixels: Option<super::CanvasPixels>,
    },
}

/// See `filemar_plugin_api::abi::FmFileOperation`; `id` is the plugin's handle for its events.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileOperation {
    pub id: u64,
    /// `OP_*`.
    pub kind: u32,
    pub sources: Vec<String>,
    pub target: String,
    pub targets: Vec<String>,
    /// `CONFLICT_*`.
    pub conflict: u32,
    /// `OPF_*`.
    pub flags: u32,
    pub list: ListRef,
    /// `ARCHIVE_*`.
    pub format: u32,
    /// 0–9 or `ARCHIVE_LEVEL_DEFAULT`.
    pub level: u32,
    pub attributes: Attributes,
}

/// See `filemar_plugin_api::abi::FmAttributes`.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Attributes {
    /// `ATTR_*`.
    pub set: u32,
    pub clear: u32,
    /// Seconds since the Unix epoch; `ATTR_TIME_KEEP`: unchanged.
    pub modified: i64,
    pub accessed: i64,
    pub created: i64,
}

/// See `filemar_plugin_api::abi::FmSearch`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Search {
    pub list: ListRef,
    /// Empty: the list's folder.
    pub folder: String,
    /// Empty: ends a search.
    pub query: String,
    /// `SEARCH_*`.
    pub scope: u32,
}
