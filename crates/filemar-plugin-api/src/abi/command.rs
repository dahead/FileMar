//! Commands, the context menu entries that run them and what a command is run on.
//!
//! In API 0.9 a context menu entry is registered for one place, with what that place needs: files by extension
//! ([`FmFileMenuItem`]), folders, the background of a folder and other navigation pane entries ([`FmMenuEntry`]),
//! drives by kind ([`FmDriveMenuItem`]) and the plugin's own nodes by node type ([`FmNodeMenuItem`]). A command
//! that belongs in several places gets an entry in each. An entry may name one of the plugin's menus as its parent
//! ([`super::FmMenu`]): it is shown in that submenu ("Export ▸ CSV"). A plugin built for API 0.8 registers one
//! [`FmMenuItem`] with `MENU_*` flags.

use super::{FmStr, FmStrList};

/// [`FmMenuItem::targets`]: the context menu of selected files.
pub const MENU_FILES: u32 = 1 << 0;
/// [`FmMenuItem::targets`]: the context menu of selected folders.
pub const MENU_FOLDERS: u32 = 1 << 1;
/// [`FmMenuItem::targets`]: the context menu of the folder background (nothing selected).
pub const MENU_BACKGROUND: u32 = 1 << 2;
/// [`FmMenuItem::targets`]: the context menu of drives (sidebar, This PC).
pub const MENU_DRIVES: u32 = 1 << 3;
/// [`FmMenuItem::targets`]: the context menu of other navigation pane entries.
pub const MENU_SIDEBAR: u32 = 1 << 4;
/// [`FmMenuItem::targets`]: the context menu of the plugin's own navigation pane entries ([`FmSidebarEntry`]).
pub const MENU_OWN_ENTRIES: u32 = 1 << 5;
/// All targets this API version knows.
pub const MENU_ALL: u32 = MENU_FILES | MENU_FOLDERS | MENU_BACKGROUND | MENU_DRIVES | MENU_SIDEBAR | MENU_OWN_ENTRIES;

/// A command: shows up in the command palette, can get a shortcut and is what buttons and menu entries run.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCommand {
    pub size: usize,
    pub id: FmStr,
    /// Shown in menus and the command palette, in filemar's language ([`FmHostApi::language`]).
    pub title: FmStr,
    /// Longer text for tooltips; may be empty.
    pub description: FmStr,
    /// Default shortcut in GPUI's keystroke notation (`"ctrl-shift-t"`); empty for none. The user can change it.
    pub shortcut: FmStr,
}

/// A context menu entry of API 0.9 that needs nothing but its command: for selected folders
/// (`register_folder_menu_item`), the background of a folder (`register_background_menu_item`) and navigation
/// pane entries that are neither drives nor the plugin's nodes (`register_sidebar_menu_item`). Its title is the
/// command's title.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmMenuEntry {
    pub size: usize,
    pub id: FmStr,
    /// Id of a command this plugin registered.
    pub command: FmStr,
    /// Id of one of the plugin's menus ([`super::FmMenu`]) the entry is shown in; empty: the place itself.
    pub parent: FmStr,
}

/// A context menu entry for selected files (`register_file_menu_item`, API 0.9).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmFileMenuItem {
    pub size: usize,
    pub id: FmStr,
    pub command: FmStr,
    /// Only when every selected file has one of these extensions (without the dot, compared
    /// case-insensitively); empty: all files.
    pub extensions: FmStrList,
    /// Id of one of the plugin's menus ([`super::FmMenu`]) the entry is shown in; empty: the menu itself.
    pub parent: FmStr,
}

/// A context menu entry for drives in the navigation pane and This PC (`register_drive_menu_item`, API 0.9).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmDriveMenuItem {
    pub size: usize,
    pub id: FmStr,
    pub command: FmStr,
    /// Only for drives of these kinds (`DRIVE_*` flags); 0: every drive.
    pub drive_kinds: u32,
    /// Id of one of the plugin's menus ([`super::FmMenu`]) the entry is shown in; empty: the menu itself.
    pub parent: FmStr,
}

/// A context menu entry for the plugin's own nodes, in lists and in the navigation pane
/// (`register_node_menu_item`, API 0.9). The command is invoked with the nodes' paths as its selection.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmNodeMenuItem {
    pub size: usize,
    pub id: FmStr,
    pub command: FmStr,
    /// Only when every selected node is of one of these node types (ids of registered types); empty: every node
    /// of the plugin.
    pub node_types: FmStrList,
    /// Id of one of the plugin's menus ([`super::FmMenu`]) the entry is shown in; empty: the menu itself.
    pub parent: FmStr,
}

/// A context menu entry of a plugin built for API 0.8 that runs one of the plugin's commands (its title is the
/// command's title).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmMenuItem {
    pub size: usize,
    pub id: FmStr,
    /// Id of a command this plugin registered.
    pub command: FmStr,
    /// Where it appears: `MENU_*` flags.
    pub targets: u32,
    /// For [`MENU_FILES`]: only when every selected file has one of these extensions (without the dot, compared
    /// case-insensitively). Empty: all files.
    pub extensions: FmStrList,
    /// For [`MENU_DRIVES`]: only for drives of these kinds (`DRIVE_*` flags). 0: every drive.
    pub drive_kinds: u32,
}

/// What a command was run on.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmInvocation {
    pub size: usize,
    /// Id of the plugin's command.
    pub command: FmStr,
    /// Folder of the list the command was run in (a path, or a virtual folder such as `trash:`); may be empty.
    pub folder: FmStr,
    /// Full paths of the selected items (or the drive / sidebar entry of the context menu).
    pub selection: FmStrList,
    /// Full path of the focused item; empty if none.
    pub focused: FmStr,
}
