//! What a plugin adds to filemar's window besides menus and lists: buttons and toolbars, menu bar entries, status
//! bar items and providers. Everything is declarative – plugins describe it, filemar draws it.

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

/// The file types a provider answers for: an icon provider (`register_icon_provider`), a thumbnail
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

/// A preview provider (`register_preview_provider`): the preview pane and quick look.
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

/// A Properties provider (`register_properties_provider`): a section of the Properties dialog.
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
