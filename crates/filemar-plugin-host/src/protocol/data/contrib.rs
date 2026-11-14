//! Contributions (commands, columns, marks, …) and the plugin's per-folder data.

use serde::{Deserialize, Serialize};

/// Something a plugin adds to filemar. Ids are the plugin's own (filemar adds its prefix). Texts are translated.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Contribution {
    Command {
        id: String,
        title: String,
        description: String,
        shortcut: String,
    },
    MenuItem {
        id: String,
        command: String,
        targets: u32,
        extensions: Vec<String>,
        drive_kinds: u32,
    },
    Column(Column),
    Mark(Mark),
    Icon(Icon),
    Button(Button),
    Toolbar {
        id: String,
        title: String,
    },
    MenuBarItem {
        id: String,
        command: String,
        menu: u32,
    },
    StatusItem(StatusItem),
    Provider(Provider),
    Setting(Setting),
    SidebarSection {
        id: String,
        title: String,
    },
    VirtualFolder(VirtualFolder),
    /// What levels of the plugin's virtual file systems offer (API 0.9); one of a known id replaces it.
    Profile(super::Profile),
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
            Contribution::Profile(p) => &p.id,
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
    /// Sort column on first show (`"name"`, `"plugin:<id>"`, …); empty: unchanged.
    pub sort: String,
    /// `SORT_*`.
    pub sort_order: u32,
    /// Id of one of the plugin's columns to group by on first show; empty: unchanged.
    pub group_by: String,
    /// `VIEW_*`; `VIEW_DEFAULT`: unchanged.
    pub view: u32,
    /// API 0.9: the scheme of its addresses; empty: a folder of API 0.4–0.8 (an argument instead of segments).
    pub scheme: String,
    /// API 0.9: what joins the segments of its addresses.
    pub separator: String,
    /// API 0.9: the id of the profile of its levels that name none.
    pub profile: String,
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
    /// `color` in a dark theme; alpha 0: `color`.
    pub color_dark: u32,
}

/// See `filemar_plugin_api::abi::FmFolderData`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct FolderData {
    pub folder: String,
    /// (item name, mark id); a name may come several times (several marks, in order).
    pub marks: Vec<(String, String)>,
    pub status: String,
    /// Per-item cell texts.
    pub cells: Vec<Cell>,
}

/// Item `name` (as in [`FolderData::marks`]) shows `text` in the plugin's column `column`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Cell {
    pub name: String,
    pub column: String,
    pub text: String,
}
