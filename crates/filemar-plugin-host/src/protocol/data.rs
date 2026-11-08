//! The data the IPC messages carry: contributions, events, queries and their replies, actions and provided data.
//! Each mirrors a struct of `filemar_plugin_api::abi` as owned values.

use serde::{Deserialize, Serialize};

/// Something a plugin adds to filemar. Ids are the plugin's own (filemar adds its prefix). Texts are translated.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Contribution {
    Command { id: String, title: String, description: String, shortcut: String },
    MenuItem { id: String, command: String, targets: u32, extensions: Vec<String>, drive_kinds: u32 },
    Column(Column),
    Mark(Mark),
    Icon(Icon),
    Button(Button),
    Toolbar { id: String, title: String },
    MenuBarItem { id: String, command: String, menu: u32 },
    StatusItem(StatusItem),
    Provider(Provider),
    Setting(Setting),
    SidebarSection { id: String, title: String },
    VirtualFolder(VirtualFolder),
}

impl Contribution {
    pub fn id(&self) -> &str {
        match self {
            Contribution::Command { id, .. }
            | Contribution::MenuItem { id, .. }
            | Contribution::Toolbar { id, .. }
            | Contribution::MenuBarItem { id, .. }
            | Contribution::SidebarSection { id, .. } => id,
            Contribution::Column(c) => &c.id,
            Contribution::Mark(m) => &m.id,
            Contribution::Icon(i) => &i.id,
            Contribution::Button(b) => &b.id,
            Contribution::StatusItem(s) => &s.id,
            Contribution::Provider(p) => &p.id,
            Contribution::Setting(s) => &s.id,
            Contribution::VirtualFolder(v) => &v.id,
        }
    }
}

/// See `filemar_plugin_api::abi::FmColumn`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Column {
    pub id: String,
    pub title: String,
    pub description: String,
    pub width: u32,
    pub align: u32,
    /// `COLUMN_*`.
    pub flags: u32,
}

/// See `filemar_plugin_api::abi::FmMark`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Mark {
    pub id: String,
    /// Column id; empty: none.
    pub column: String,
    pub text: String,
    pub label: String,
    pub color: u32,
    pub color_dark: u32,
    pub flags: u32,
    /// Icon ids; empty: none.
    pub icon: String,
    pub overlay: String,
}

/// See `filemar_plugin_api::abi::FmIcon`: straight RGBA.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Icon {
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub drive_kinds: u32,
}

impl std::fmt::Debug for Icon {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Icon({} {}x{}, drives {:#x})", self.id, self.width, self.height, self.drive_kinds)
    }
}

/// See `filemar_plugin_api::abi::FmButton`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Button {
    pub id: String,
    pub command: String,
    /// Toolbar id; empty: the command bar.
    pub toolbar: String,
    pub icon: String,
    pub label: String,
}

/// See `filemar_plugin_api::abi::FmStatusItem`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct StatusItem {
    pub id: String,
    pub text: String,
    pub tooltip: String,
    pub icon: String,
    pub command: String,
}

/// See `filemar_plugin_api::abi::FmProvider`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Provider {
    pub id: String,
    /// `PROVIDER_*`.
    pub kind: u32,
    pub title: String,
    /// Lowercase, without the dot; empty: every file.
    pub extensions: Vec<String>,
    /// `PROVIDE_*`.
    pub flags: u32,
}

/// See `filemar_plugin_api::abi::FmSetting`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Setting {
    pub id: String,
    /// `SETTING_*`.
    pub kind: u32,
    pub title: String,
    pub description: String,
    pub default: String,
    /// (value, label).
    pub choices: Vec<(String, String)>,
    pub min: f64,
    pub max: f64,
}

impl Eq for Setting {}

/// See `filemar_plugin_api::abi::FmVirtualFolder`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct VirtualFolder {
    pub id: String,
    pub title: String,
    /// Icon id; empty: none.
    pub icon: String,
    /// `VIRTUAL_*`.
    pub flags: u32,
}

/// See `filemar_plugin_api::abi::FmSidebarEntry`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SidebarEntry {
    pub label: String,
    pub path: String,
    pub tooltip: String,
    /// Icon id; empty: none.
    pub icon: String,
    /// `0xAARRGGBB`; alpha 0: none.
    pub color: u32,
}

/// See `filemar_plugin_api::abi::FmFolderData`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct FolderData {
    pub folder: String,
    /// (item name, mark id); a name may come several times (several marks, in order).
    pub marks: Vec<(String, String)>,
    pub status: String,
}

/// An event for a plugin; see `filemar_plugin_api::abi::FmEvent`. Theme, language and setting events also update
/// what the host keeps for the plugin.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Event {
    /// `reason`: `FOLDER_*`.
    Folder {
        folder: String,
        reason: u32,
    },
    Selection {
        window: String,
        folder: String,
        paths: Vec<String>,
    },
    Tab {
        window: String,
        tab: u64,
        folder: String,
    },
    Theme(Theme),
    Language(String),
    /// `APP_*`.
    App(u32),
    /// `button` / `choice`: -1 for none.
    Dialog {
        id: u64,
        button: i64,
        text: String,
        choice: i64,
    },
    /// `result`: `RESULT_*`.
    Operation {
        id: u64,
        result: u32,
        text: String,
    },
    ProgressCancelled(u64),
    Setting {
        id: String,
        value: String,
    },
}

impl Event {
    /// The `EVENT_*` flag of the event.
    pub fn flag(&self) -> u32 {
        use filemar_plugin_api::abi::*;
        match self {
            Event::Folder { .. } => EVENT_FOLDER,
            Event::Selection { .. } => EVENT_SELECTION,
            Event::Tab { .. } => EVENT_TAB,
            Event::Theme(_) => EVENT_THEME,
            Event::Language(_) => EVENT_LANGUAGE,
            Event::App(_) => EVENT_APP,
            Event::Dialog { .. } => EVENT_DIALOG,
            Event::Operation { .. } => EVENT_OPERATION,
            Event::ProgressCancelled(_) => EVENT_PROGRESS,
            Event::Setting { .. } => EVENT_SETTING,
        }
    }

    /// Answers and settings reach the plugin without a subscription.
    pub fn always(&self) -> bool {
        self.flag() & filemar_plugin_api::abi::EVENT_ALL == 0
    }
}

/// See `filemar_plugin_api::abi::FmTheme` (colors `0xAARRGGBB`).
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Theme {
    pub dark: bool,
    pub window: u32,
    pub content: u32,
    pub layer: u32,
    pub text: u32,
    pub text_secondary: u32,
    pub accent: u32,
    pub divider: u32,
    pub error: u32,
    pub warning: u32,
    pub success: u32,
}

/// What a plugin asks filemar (answered by a [`Reply`]).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Query {
    /// `LIST_*`.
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

/// What filemar asks a provider for; see `filemar_plugin_api::abi::FmProvideRequest`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProvideRequest {
    pub provider: String,
    pub kind: u32,
    pub path: String,
    pub extension: String,
    pub pixels: u32,
    pub paths: Vec<String>,
    /// `PROVIDER_FOLDER`: the virtual folder's argument.
    pub argument: String,
}

/// A line of a provided document: style, level and runs (text, `SPAN_*`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct DocLine {
    /// `LINE_*`.
    pub style: u32,
    pub level: u32,
    pub spans: Vec<(String, u32)>,
}

/// A provider's answer; see `filemar_plugin_api::abi::FmProvided`.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum Provided {
    Image {
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    },
    Document {
        lines: Vec<DocLine>,
        wrap: bool,
        caption: String,
    },
    Rows(Vec<(String, String)>),
    /// A virtual folder's items (full paths) and its status bar text.
    Items {
        paths: Vec<String>,
        status: String,
    },
}

impl std::fmt::Debug for Provided {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Provided::Image { width, height, .. } => write!(f, "Image({width}x{height})"),
            Provided::Document { lines, .. } => write!(f, "Document({} lines)", lines.len()),
            Provided::Rows(rows) => write!(f, "Rows({rows:?})"),
            Provided::Items { paths, .. } => write!(f, "Items({} paths)", paths.len()),
        }
    }
}
