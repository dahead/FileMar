//! SDK types of the UI contributions of API 0.3: buttons, toolbars, menu bar entries, status bar items, providers,
//! settings and dialogs.

use crate::abi;

/// A button that runs a command; see [`crate::abi::FmButton`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Button<'a> {
    pub id: &'a str,
    /// Id of one of the plugin's commands.
    pub command: &'a str,
    /// Id of one of the plugin's toolbars; empty: the command bar.
    pub toolbar: &'a str,
    /// Id of one of the plugin's icons; empty: label only.
    pub icon: &'a str,
    /// Text on the button; empty: none (or the command's title without an icon).
    pub label: &'a str,
}

/// A toolbar of the plugin's own; see [`crate::abi::FmToolbar`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Toolbar<'a> {
    pub id: &'a str,
    pub title: &'a str,
}

/// The menus of the menu bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum MenuBarMenu {
    File = abi::MENUBAR_FILE,
    Edit = abi::MENUBAR_EDIT,
    View = abi::MENUBAR_VIEW,
    Go = abi::MENUBAR_GO,
    Tabs = abi::MENUBAR_TABS,
    Favorites = abi::MENUBAR_FAVORITES,
    #[default]
    Tools = abi::MENUBAR_TOOLS,
    Help = abi::MENUBAR_HELP,
}

/// An entry of a menu bar menu; see [`crate::abi::FmMenuBarItem`].
#[derive(Clone, Copy, Debug, Default)]
pub struct MenuBarItem<'a> {
    pub id: &'a str,
    pub command: &'a str,
    pub menu: MenuBarMenu,
}

/// A status bar item; see [`crate::abi::FmStatusItem`].
#[derive(Clone, Copy, Debug, Default)]
pub struct StatusItem<'a> {
    pub id: &'a str,
    pub text: &'a str,
    pub tooltip: &'a str,
    /// Id of one of the plugin's icons; empty: none.
    pub icon: &'a str,
    /// Command run on a click; empty: none.
    pub command: &'a str,
}

/// What a provider provides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum ProviderKind {
    /// The icon of a file type.
    #[default]
    Icon = abi::PROVIDER_ICON,
    /// The thumbnail of a file.
    Thumbnail = abi::PROVIDER_THUMBNAIL,
    /// The preview of a file (preview pane, quick look).
    Preview = abi::PROVIDER_PREVIEW,
    /// A section of the Properties dialog.
    Properties = abi::PROVIDER_PROPERTIES,
    /// The items of a virtual folder (API 0.4): only in [`crate::ProvideRequest::kind`], never registered.
    Folder = abi::PROVIDER_FOLDER,
    /// A file's own tab (API 0.7): its text, or a read-only document; also saving the edited text
    /// ([`crate::ProvideReason::Save`]).
    Viewer = abi::PROVIDER_VIEWER,
}

/// A provider; see [`crate::abi::FmProvider`]. [`crate::Plugin::provide`] answers it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Provider<'a> {
    pub id: &'a str,
    pub kind: ProviderKind,
    /// The heading of a Properties section.
    pub title: &'a str,
    /// Extensions without the dot; empty: every file.
    pub extensions: &'a [&'a str],
    /// Also for folders (previews, properties).
    pub folders: bool,
}

/// The kind of a setting and its choices.
#[derive(Clone, Copy, Debug, Default)]
pub enum SettingKind<'a> {
    #[default]
    Bool,
    Text,
    /// A number between `min` and `max` (both 0: any).
    Number {
        min: f64,
        max: f64,
    },
    /// One of the values, each shown with its label: `(value, label)`.
    Choice(&'a [(&'a str, &'a str)]),
}

/// A setting on the plugin's settings page; see [`crate::abi::FmSetting`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Setting<'a> {
    pub id: &'a str,
    pub kind: SettingKind<'a>,
    pub title: &'a str,
    pub description: &'a str,
    /// The value until the user changes it (`"true"` / `"false"` for a check box).
    pub default: &'a str,
}

/// A dialog; see [`crate::abi::FmDialog`]. The answer comes as [`crate::Event::Dialog`].
#[derive(Clone, Copy, Debug)]
pub enum Dialog<'a> {
    /// A message; `error` shows it as an error.
    Message { title: &'a str, text: &'a str, error: bool },
    /// A question with buttons (the first the default, the last the cancel button).
    Question { title: &'a str, text: &'a str, buttons: &'a [&'a str] },
    /// A text field.
    Input { title: &'a str, text: &'a str, value: &'a str, placeholder: &'a str },
    /// A list to pick one entry from.
    Choice { title: &'a str, text: &'a str, choices: &'a [&'a str], selected: usize },
    /// A form (API 0.9): `text` above the fields, `buttons` below them (the first the default, the last of several
    /// the cancel button; empty: OK and Cancel). The answer carries the fields' values. `keep_open`: the form stays
    /// open after a button other than the cancel button, busy until [`crate::Host::dialog_state`] says otherwise.
    Form { title: &'a str, text: &'a str, fields: &'a [crate::Field<'a>], buttons: &'a [&'a str], keep_open: bool },
}

/// Id of a dialog shown with [`crate::Host::show_dialog`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DialogId(pub u64);

/// Id of a file operation started with [`crate::Host::file_operation`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OperationId(pub u64);

/// Id of a progress card started with [`crate::Host::progress_start`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ProgressId(pub u64);

/// A navigation pane section of the plugin's own; see [`crate::abi::FmSidebarSection`].
#[derive(Clone, Copy, Debug, Default)]
pub struct SidebarSection<'a> {
    pub id: &'a str,
    pub title: &'a str,
}

/// An entry of a navigation pane section; see [`crate::abi::FmSidebarEntry`].
#[derive(Clone, Copy, Debug, Default)]
pub struct SidebarEntry<'a> {
    pub label: &'a str,
    /// A folder, or a virtual folder of the plugin ([`crate::Host::virtual_path`]).
    pub path: &'a str,
    pub tooltip: &'a str,
    /// Id of one of the plugin's icons; empty: a dot in `color`, or a folder icon.
    pub icon: &'a str,
    /// A dot before the label ([`crate::Color::TEXT`]: none).
    pub color: crate::Color,
}

/// A virtual folder of the plugin's own; see [`crate::abi::FmVirtualFolder`]. [`crate::Plugin::provide`] lists it
/// (a request of kind [`ProviderKind::Folder`]).
#[derive(Clone, Copy, Debug, Default)]
pub struct VirtualFolder<'a> {
    pub id: &'a str,
    pub title: &'a str,
    /// Id of one of the plugin's icons; empty: a folder icon.
    pub icon: &'a str,
    /// Show the "Folder" column (each item's folder). API 0.4–0.8; a folder with a scheme lists the column
    /// `"folder"` in its profile.
    pub folder_column: bool,
    /// The items can be deleted, cut, copied and renamed in the folder (API 0.5, [`crate::abi::VIRTUAL_EDITABLE`]).
    pub editable: bool,
    /// The sort when a list shows the folder for the first time (`(column, descending)`); `None`: the list's.
    /// `sort`, `group_by` and `view` are for API 0.4–0.8; a folder with a scheme leaves them to its profile.
    pub sort: Option<(crate::ListColumn<'a>, bool)>,
    /// The id of one of the plugin's columns to group by when a list shows the folder for the first time; empty:
    /// the list's grouping.
    pub group_by: &'a str,
    /// The view when a list shows the folder for the first time; `None`: the list's.
    pub view: Option<crate::View>,
    /// API 0.9, required: the scheme of the folder's addresses (`sftp`), owned by the first plugin to register it.
    /// The folder lists entries on levels ([`crate::Provided::Entries`], [`crate::Host::entries_path`]).
    pub scheme: &'a str,
    /// API 0.9: what joins the segments of its addresses (`/`, `\`, `.`).
    pub separator: &'a str,
    /// API 0.9: filemar keeps visited levels and shows them again without asking ([`crate::abi::VIRTUAL_CACHE`]).
    pub cache: bool,
    /// API 0.9, required: the id of the profile ([`crate::Profile`], registered before) of the levels that name
    /// none.
    pub profile: &'a str,
}
