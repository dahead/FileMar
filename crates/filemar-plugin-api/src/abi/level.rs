//! What filemar offers around a level of a plugin's root (API 0.9): while a list shows the children of one of the
//! plugin's containers, the plugin decides the commands, menus, buttons and status bar items around it. All of it
//! is in the profile of the level ([`super::FmProfile`]):
//!
//! - **filemar's commands** ([`super::FmProfile::commands`]): the commands about the level and its nodes that are
//!   offered there – in the command bar, the menu bar, the context menus, the command palette and as shortcuts.
//!   Those it does not name are hidden in the level, not shown disabled. A command about the window, its tabs and
//!   panes or filemar itself (New tab, Back, Settings, …) is always offered. A named command that needs something
//!   the level's container lacks (New: node types it creates, [`super::FmNodeType::creates`]; search:
//!   [`super::CAN_SEARCH`]) stays hidden; one that the selected nodes' types do not allow is left out of their
//!   context menu and disabled elsewhere.
//! - **Commands taken over** ([`FmTakeover`]): one of filemar's commands runs one of the plugin's instead of
//!   filemar's own work (26.8): "New" makes a share, Delete drops a table. It keeps its place, shortcut and icon;
//!   its title may be the plugin's. The plugin's command is invoked with the level as the folder and the selected
//!   nodes as the selection ([`super::FmInvocation`]).
//! - **The plugin's own items**: buttons of the command bar (also with a drop-down, [`super::FmButton::menu`]),
//!   menu bar entries, entries of the background's context menu and status bar items it names
//!   ([`super::FmProfile::buttons`] …) are shown in the levels of the profiles that name them, and only there. A
//!   level shows no other buttons, toolbars, menu bar entries, background entries or status bar items of plugins –
//!   neither other plugins' nor those of its own plugin that its profile does not name. The context menu of nodes
//!   holds the plugin's entries for their node types ([`super::FmNodeMenuItem`]).
//! - **Favorites**: where the profile names `AddToFavorites` or `ToggleFavorite`, nodes become favorites: filemar
//!   keeps their paths with their labels and types and opens them like the plugin's `open`
//!   ([`super::FmHostApi::set_favorite`] takes a node's path too).
//! - **Submenus everywhere**: a menu of the plugin's own ([`FmMenu`]) is shown in every place where entries name
//!   it as their parent, as one entry that opens them; menus nest by their own parent.
//!
//! filemar's command ids are those [`super::FmHostApi::get_commands`] lists (`"Copy"`, `"View(Details)"`,
//! `"SortBy(Name)"`); an id filemar does not know is ignored.

use super::FmStr;

/// One of filemar's commands that runs one of the plugin's commands in the levels of a profile
/// ([`super::FmProfile::takeovers`]). It is offered there whether or not the profile names it in `commands`, and
/// it can run while the nodes it needs are selected (a command about the selection: at least one), whatever their
/// types allow. An array element: walked by its `size`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmTakeover {
    pub size: usize,
    /// Id of filemar's command ([`super::FmCommandInfo::id`]).
    pub command: FmStr,
    /// Id of a command this plugin registered, run in its place.
    pub run: FmStr,
    /// The command's title in the level (`"New share"`), in filemar's language; empty: filemar's.
    pub title: FmStr,
}

/// Most commands a profile takes over.
pub const TAKEOVERS_MAX: usize = 64;
/// Most ids in each list of a profile's items ([`super::FmProfile::commands`], `buttons`, …).
pub const PROFILE_ITEMS_MAX: usize = 256;

/// A menu of the plugin's own ([`super::FmHostApi::register_menu`]): shown as one entry with its title wherever
/// entries name it as their parent, opening them; or the drop-down of a button ([`super::FmButton::menu`]).
/// Registering an id again replaces the menu.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmMenu {
    pub size: usize,
    pub id: FmStr,
    /// The entry's text, in filemar's language.
    pub title: FmStr,
    /// Id of another menu of the plugin it is shown in (a submenu of a submenu); empty: the place of its entries.
    /// At most [`MENU_DEPTH_MAX`] menus deep.
    pub parent: FmStr,
}

/// How deep the plugin's menus nest.
pub const MENU_DEPTH_MAX: usize = 8;
