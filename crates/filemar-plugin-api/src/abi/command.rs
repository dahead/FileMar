//! Commands, the context menu entries that run them and what a command is run on.
//!
//! A context menu entry is registered for one place, with what that place needs: files by extension
//! ([`FmFileMenuItem`]), folders, the background of a folder and other navigation pane entries ([`FmMenuEntry`]),
//! drives by kind ([`FmDriveMenuItem`]) and the plugin's own nodes by node type ([`FmNodeMenuItem`]). A command
//! that belongs in several places gets an entry in each. An entry may name one of the plugin's menus as its parent
//! ([`super::FmMenu`]): it is shown in that submenu ("Export ▸ CSV").

use super::{FmStr, FmStrList};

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

/// A context menu entry that needs nothing but its command: for selected folders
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

/// A context menu entry for selected files (`register_file_menu_item`).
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

/// A context menu entry for drives in the navigation pane and This PC (`register_drive_menu_item`).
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
/// (`register_node_menu_item`). The command is invoked with the nodes' paths as its selection.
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
