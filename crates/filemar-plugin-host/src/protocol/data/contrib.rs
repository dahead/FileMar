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
        /// `MENU_*` flags of the ABI, or [`MENU_NODES`].
        targets: u32,
        extensions: Vec<String>,
        drive_kinds: u32,
        /// [`MENU_NODES`]: the ids of the plugin's node types the entry is for; empty: every one.
        node_types: Vec<String>,
        /// Id of the plugin's menu ([`Contribution::Menu`]) the entry is shown in; empty: the place itself.
        parent: String,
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
        /// Id of the plugin's menu the entry is shown in; empty: `menu` itself.
        parent: String,
    },
    /// A menu of the plugin's own: a submenu or a button's drop-down (API 0.9); one of a known id replaces it.
    Menu(Menu),
    StatusItem(StatusItem),
    Provider(Provider),
    Setting(Setting),
    SidebarSection {
        id: String,
        title: String,
        /// The path of the node whose children the section shows (API 0.9); empty: the plugin sets its entries.
        node: String,
    },
    VirtualFolder(VirtualFolder),
    /// API 0.9; one of a known id replaces it.
    NodeType(super::NodeType),
    /// API 0.9; one of a known id replaces it.
    Field(super::Field),
    /// How the children of containers are shown (API 0.9); one of a known id replaces it.
    Profile(super::Profile),
    /// What the plugin shows itself (API 0.9); one of a known id replaces it.
    Surface(super::Surface),
}

impl Contribution {
    pub fn id(&self) -> &str {
        match self {
            Contribution::Command { id, .. }
            | Contribution::MenuItem { id, .. }
            | Contribution::Toolbar { id, .. }
            | Contribution::MenuBarItem { id, .. }
            | Contribution::SidebarSection { id, .. } => id,
            Contribution::Menu(m) => &m.id,
            Contribution::Column(c) => &c.id,
            Contribution::Mark(m) => &m.id,
            Contribution::Icon(i) => &i.id,
            Contribution::Button(b) => &b.id,
            Contribution::StatusItem(s) => &s.id,
            Contribution::Provider(p) => &p.id,
            Contribution::Setting(s) => &s.id,
            Contribution::VirtualFolder(v) => &v.id,
            Contribution::NodeType(t) => &t.id,
            Contribution::Field(f) => &f.id,
            Contribution::Profile(p) => &p.id,
            Contribution::Surface(s) => &s.id,
        }
    }
}

/// [`Contribution::MenuItem::targets`]: the context menu of the plugin's own nodes (API 0.9). The bit after the
/// `MENU_*` flags of the ABI.
pub const MENU_NODES: u32 = 1 << 6;
/// [`Contribution::MenuItem::targets`]: the drop-down of a button (API 0.9); `parent` names the menu.
pub const MENU_DROPDOWN: u32 = 1 << 7;

/// See `filemar_plugin_api::abi::FmMenu`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Menu {
    pub id: String,
    pub title: String,
    /// Id of the menu it is shown in; empty: the place of its entries.
    pub parent: String,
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
    /// The image is for dark themes.
    pub dark: bool,
    /// The icon has this one image (a plugin of API 0.8); false: the image joins the icon's other images and
    /// replaces the one of its size and theme.
    pub only: bool,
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
    /// Id of the plugin's menu shown as the button's drop-down (API 0.9); empty: none.
    pub menu: String,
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
    /// The provider is asked about nodes with contents too (a plugin of API 0.9, which reads them with the host's
    /// `read`); false: about real files only.
    pub nodes: bool,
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

/// A virtual folder (`filemar_plugin_api::abi::FmVirtualFolder`) or, with a scheme, a root of nodes
/// (`filemar_plugin_api::abi::FmRoot`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct VirtualFolder {
    pub id: String,
    pub title: String,
    /// Icon id; empty: none.
    pub icon: String,
    /// `VIRTUAL_*`; for a root [`VIRTUAL_CACHE`] or 0.
    pub flags: u32,
    /// Sort column on first show (`"name"`, `"plugin:<id>"`, …); empty: unchanged.
    pub sort: String,
    /// `SORT_*`.
    pub sort_order: u32,
    /// Id of one of the plugin's columns to group by on first show; empty: unchanged.
    pub group_by: String,
    /// `VIEW_*`; `VIEW_DEFAULT`: unchanged.
    pub view: u32,
    /// A root: the scheme of its addresses; empty: a virtual folder (an argument instead of a chain).
    pub scheme: String,
    /// A root: what joins the ids of its addresses.
    pub separator: String,
    /// A root: the id of the profile of its containers that name none.
    pub profile: String,
    /// A root: the id of its node type.
    pub node_type: String,
}

/// [`VirtualFolder::flags`] of a root: filemar keeps visited children (`ROOT_CACHE`). The bit after the
/// `VIRTUAL_*` flags of the ABI.
pub const VIRTUAL_CACHE: u32 = 1 << 2;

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
    /// The entry is a node of this type of the plugin's (a section that shows a node's children); empty: no node.
    pub node_type: String,
    /// A node that is a container: a click shows its children in the list.
    pub container: bool,
    /// A node that has children the navigation pane can show (`NODE_HAS_CHILDREN`): it expands.
    pub has_children: bool,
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

/// One part of a plugin's data of a folder (API 0.9), replacing that part only. Items are named as in
/// [`FolderData::marks`].
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum FolderPart {
    /// (item name, mark id); a name may come several times (several marks, in order).
    Marks(Vec<(String, String)>),
    /// (item name, value) of the plugin's field `field`: a text, or a number in decimal digits for a field whose
    /// kind is a number, a size or a time.
    Values { field: String, values: Vec<(String, String)> },
    /// The status bar text while the folder is shown; empty: none.
    Status(String),
}
