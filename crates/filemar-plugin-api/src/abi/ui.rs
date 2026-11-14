//! What a plugin adds to filemar's window besides menus and lists: buttons and toolbars, menu bar entries, status
//! bar items, providers, settings and dialogs. Everything is declarative – plugins describe it, filemar draws it.

use super::{FmStr, FmStrList};

/// A button that runs one of the plugin's commands (or opens its drop-down); its tooltip is the command's title with its shortcut (and the
/// command's description).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmButton {
    pub size: usize,
    pub id: FmStr,
    /// Id of a command of this plugin; empty (API 0.9): the button only opens its drop-down (`menu`).
    pub command: FmStr,
    /// Id of a toolbar of this plugin ([`FmToolbar`]); empty: the command bar (after filemar's own buttons).
    pub toolbar: FmStr,
    /// Id of a registered icon ([`super::FmIcon`]); empty: the button shows its label only.
    pub icon: FmStr,
    /// Text on the button (next to the icon); empty: none, or the command's title when there is no icon.
    pub label: FmStr,
    /// Id of one of the plugin's menus ([`super::FmMenu`], API 0.9): the button has a drop-down with the entries
    /// registered for it ([`super::FmHostApi::register_dropdown_item`]). With a command the button runs it and a
    /// small arrow next to it opens the drop-down; with an empty `command` the whole button opens it. Empty: no
    /// drop-down.
    pub menu: FmStr,
}

/// A toolbar of the plugin's own: a row of its buttons below the command bar. View → Toolbars shows and hides it.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmToolbar {
    pub size: usize,
    pub id: FmStr,
    /// Its name in View → Toolbars.
    pub title: FmStr,
}

/// [`FmMenuBarItem::menu`]: the menus of filemar's menu bar.
pub const MENUBAR_FILE: u32 = 1;
pub const MENUBAR_EDIT: u32 = 2;
pub const MENUBAR_VIEW: u32 = 3;
pub const MENUBAR_GO: u32 = 4;
pub const MENUBAR_TABS: u32 = 5;
pub const MENUBAR_FAVORITES: u32 = 6;
pub const MENUBAR_TOOLS: u32 = 7;
pub const MENUBAR_HELP: u32 = 8;

/// An entry in a menu of the menu bar that runs one of the plugin's commands (its title is the command's title).
/// The plugin's entries follow filemar's own, below a separator.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmMenuBarItem {
    pub size: usize,
    pub id: FmStr,
    pub command: FmStr,
    /// `MENUBAR_*`.
    pub menu: u32,
    /// Id of one of the plugin's menus ([`super::FmMenu`], API 0.9) the entry is shown in; empty: `menu` itself.
    pub parent: FmStr,
}

/// An item at the right end of the status bar of every window: an icon and / or a short text; a click runs a
/// command.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmStatusItem {
    pub size: usize,
    pub id: FmStr,
    /// Short text (e.g. `"main"`); may be empty. Change it with `set_status_item`.
    pub text: FmStr,
    pub tooltip: FmStr,
    /// Id of a registered icon; empty: none.
    pub icon: FmStr,
    /// Id of a command of this plugin run on a click; empty: none.
    pub command: FmStr,
}

/// [`FmProvider::kind`]: the icon of a file type – asked once per extension and size, kept for the session. The
/// answer is an image (`DATA_IMAGE`).
pub const PROVIDER_ICON: u32 = 1;
/// The thumbnail of a file (when the list shows thumbnails) – an image (`DATA_IMAGE`).
pub const PROVIDER_THUMBNAIL: u32 = 2;
/// The preview of a file in the preview pane and quick look – an image or a document (`DATA_DOCUMENT`).
pub const PROVIDER_PREVIEW: u32 = 3;
/// A section of the Properties dialog – label / value rows (`DATA_ROWS`).
pub const PROVIDER_PROPERTIES: u32 = 4;
/// The items of one of the plugin's virtual folders (API 0.4; `FmProvideRequest::provider` is the folder's id) –
/// their full paths (`DATA_ITEMS`). Not registered as a provider: every virtual folder is asked this way.
pub const PROVIDER_FOLDER: u32 = 5;
/// A file's own tab (API 0.7): when the user enters the path of a file with one of the provider's extensions in the
/// address bar (or a plugin's `navigate` names it, API 0.8), filemar opens a tab for it and asks the provider for its
/// content – text the user may switch to
/// editing (`DATA_TEXT`) or a read-only document (`DATA_DOCUMENT`). `FmProvideRequest::reason` is `PROVIDE_FIRST`
/// when the tab opens, `PROVIDE_REFRESH` when the user reloads it and `PROVIDE_SAVE` when the user saves the edited
/// text (`FmProvideRequest::text`): the plugin writes the file and answers `DATA_SAVED`, or `DATA_ERROR` with the
/// reason. Without the plugin the address bar opens the file with its default application.
pub const PROVIDER_VIEWER: u32 = 6;

/// [`FmProvider::flags`]: also for folders (previews, properties).
pub const PROVIDE_FOLDERS: u32 = 1 << 0;

/// The file types a provider of API 0.9 answers for: an icon provider (`register_icon_provider`), a thumbnail
/// provider (`register_thumbnail_provider`) and a viewer provider (`register_viewer_provider`). The first provider
/// registered for a type wins; filemar's own icons and thumbnails are used when the plugin hands over nothing.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmFileTypes {
    pub size: usize,
    /// The provider's id: the requests name it.
    pub id: FmStr,
    /// File extensions without the dot, compared case-insensitively; empty: every file.
    pub extensions: FmStrList,
}

/// A preview provider of API 0.9 (`register_preview_provider`): the preview pane and quick look.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmPreviewProvider {
    pub size: usize,
    pub id: FmStr,
    /// File extensions without the dot; empty: every file.
    pub extensions: FmStrList,
    /// 1: also for folders.
    pub folders: u32,
}

/// A Properties provider of API 0.9 (`register_properties_provider`): a section of the Properties dialog.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmPropertiesProvider {
    pub size: usize,
    pub id: FmStr,
    /// The heading of the section, in filemar's language.
    pub title: FmStr,
    /// File extensions without the dot; empty: every file.
    pub extensions: FmStrList,
    /// 1: also for folders.
    pub folders: u32,
}

/// A provider of a plugin built for API 0.8, of any kind in one struct: something filemar asks the plugin for
/// when it shows items of some types; answered by
/// [`super::FmPluginApi::provide`]. The first provider registered for a type wins (filemar's own icons,
/// thumbnails and previews are used when the plugin hands over nothing).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmProvider {
    pub size: usize,
    pub id: FmStr,
    /// `PROVIDER_*`.
    pub kind: u32,
    /// The heading of a Properties section; may be empty for the other kinds.
    pub title: FmStr,
    /// File extensions without the dot, compared case-insensitively; empty: every file.
    pub extensions: FmStrList,
    /// `PROVIDE_*` flags.
    pub flags: u32,
}

/// [`FmSetting::kind`]: a check box; values `"true"` / `"false"`.
pub const SETTING_BOOL: u32 = 1;
/// A text field.
pub const SETTING_TEXT: u32 = 2;
/// A number field (`min` to `max`); the value is the number as text.
pub const SETTING_NUMBER: u32 = 3;
/// A drop-down with `choices` (the values) shown as `choice_labels`.
pub const SETTING_CHOICE: u32 = 4;

/// A setting of a plugin built for API 0.8 (API 0.9: [`super::FmControl`] with
/// [`super::FmHostApi::define_setting`]) on the plugin's own settings page (Settings → Plugins → the plugin →
/// Settings). filemar stores the
/// values; the plugin reads them with `get_setting` and hears about changes through `EVENT_SETTING`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmSetting {
    pub size: usize,
    pub id: FmStr,
    /// `SETTING_*`.
    pub kind: u32,
    pub title: FmStr,
    /// Help text below the setting; may be empty.
    pub description: FmStr,
    /// The value until the user changes it.
    pub default: FmStr,
    /// [`SETTING_CHOICE`]: the values.
    pub choices: FmStrList,
    /// [`SETTING_CHOICE`]: what the user sees for each value; empty: the values.
    pub choice_labels: FmStrList,
    /// [`SETTING_NUMBER`]: the range (both 0: any number).
    pub min: f64,
    pub max: f64,
}

/// [`FmDialog::kind`]: a message with an OK button (or `buttons`).
pub const DIALOG_MESSAGE: u32 = 1;
/// A question with `buttons` (the first is the default, the last the cancel button).
pub const DIALOG_QUESTION: u32 = 2;
/// A text field (`value`: the text to start with, `placeholder`: an example) with OK and Cancel (or `buttons`).
pub const DIALOG_INPUT: u32 = 3;
/// A list of `choices` to pick one from (`selected`: the one selected at the start) with OK and Cancel.
pub const DIALOG_CHOICE: u32 = 4;

/// A modal dialog of a plugin built for API 0.8 (API 0.9: [`super::FmForm`]), drawn by filemar. Esc, the close button and the cancel button cancel it: `EVENT_DIALOG` with
/// `value` -1, an empty `text` and `choice` -1. The cancel button is the last of several buttons of a question, a
/// text field or a list – filemar's own "Cancel" or the last of `buttons`; a message has none. So `value` is never
/// the index of the last of several buttons, and a plugin acts only on the button it means (`value` 0 for the
/// default), never on `text` or `choice` alone.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmDialog {
    pub size: usize,
    /// `DIALOG_*`.
    pub kind: u32,
    pub title: FmStr,
    /// The message or question; may be empty for input and choice dialogs.
    pub text: FmStr,
    /// Button texts, the default first; empty: filemar's (OK, or OK and Cancel).
    pub buttons: FmStrList,
    pub value: FmStr,
    pub placeholder: FmStr,
    pub choices: FmStrList,
    pub selected: u32,
    /// `LOG_ERROR` / `LOG_WARN` show the message as an error / a warning; anything else as information.
    pub level: u32,
}
