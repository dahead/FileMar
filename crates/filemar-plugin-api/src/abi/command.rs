//! Commands, the context menu entries that run them and what a command is run on (API 0.1).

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

/// A context menu entry that runs one of the plugin's commands (its title is the command's title).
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
