//! What the running plugins contributed: their commands and context menu items. The menus, the command palette and
//! the keyboard look them up here; nothing is asked of a plugin until one of its commands runs.

use crate::commands::key::KeyboardShortcut;
use crate::commands::{alias_command, keymap};
use filemar_plugin_api::abi::{MENU_BACKGROUND, MENU_DRIVES, MENU_FILES, MENU_FOLDERS, MENU_OWN_ENTRIES, MENU_SIDEBAR};
use filemar_plugin_host::client::{Contribution, MENU_DROPDOWN, MENU_NODES};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Prefix of a plugin command's id in filemar (`plugin.<plugin id>.<command id>`), e.g. in the shortcut settings.
pub const COMMAND_PREFIX: &str = "plugin.";

/// A command of a running plugin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginCommand {
    /// The plugin's manifest id.
    pub plugin: String,
    /// The plugin's own id of the command.
    pub id: String,
    /// filemar's id: [`COMMAND_PREFIX`]`<plugin>.<id>`.
    pub key: String,
    pub title: String,
    pub description: String,
    /// The plugin's default shortcut (the user's change in the settings wins).
    pub default_shortcut: Option<KeyboardShortcut>,
}

/// A context menu entry of a running plugin.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PluginMenuItem {
    plugin: String,
    id: String,
    /// The plugin's own id of the command it runs.
    command: String,
    /// `MENU_*` flags.
    targets: u32,
    /// Lowercase, without the dot; empty: every file.
    extensions: Vec<String>,
    /// `DRIVE_*` flags; 0: every drive.
    drive_kinds: u32,
    /// The ids of the plugin's node types an entry for nodes is for; empty: every one.
    node_types: Vec<String>,
    /// The plugin's menu the entry is shown in; empty: the menu itself.
    parent: String,
}

/// A context menu entry that belongs in a menu: its command, its plugin and the plugin's menu it is shown in.
#[derive(Clone, Copy, Debug)]
pub struct MenuHit<'a> {
    pub command: &'a PluginCommand,
    /// The plugin's menu the entry is shown in; empty: the menu itself.
    pub parent: &'a str,
}

/// Where a context menu opened.
#[derive(Clone, Copy, Debug)]
pub enum MenuTarget<'a> {
    /// Selected items of a list: (path, is a folder).
    Items(&'a [(PathBuf, bool)]),
    /// The free space of a list (nothing selected).
    Background,
    /// A drive (navigation pane, This PC) with its `DRIVE_*` flag (0: not known).
    Drive(u32),
    /// Another navigation pane entry.
    Sidebar,
    /// An entry of this plugin's own navigation pane section.
    OwnEntry(&'a str),
    /// Nodes of the plugin `plugin` (selected in a list, or one in the navigation pane) with the ids of their
    /// node types.
    Nodes { plugin: &'a str, types: &'a [&'a str] },
    /// The free space of a level of `plugin`'s root: the entries its profile names (`items`), in that order.
    LevelBackground { plugin: &'a str, items: &'a [String] },
    /// The drop-downs of `plugin`'s buttons.
    Dropdown(&'a str),
}

/// The commands and menu items of every running plugin.
#[derive(Default)]
pub struct Contributions {
    commands: Vec<PluginCommand>,
    menu_items: Vec<PluginMenuItem>,
}

/// filemar's id of a plugin's command.
pub fn command_key(plugin: &str, id: &str) -> String {
    format!("{COMMAND_PREFIX}{plugin}.{id}")
}

impl Contributions {
    /// Adds what `plugin` contributed; a contribution with an id it used before replaces the old one.
    pub fn add(&mut self, plugin: &str, contribution: Contribution) {
        match contribution {
            Contribution::Command { id, title, description, shortcut } => {
                self.commands.retain(|c| !(c.plugin == plugin && c.id == id));
                self.commands.push(PluginCommand {
                    plugin: plugin.to_owned(),
                    key: command_key(plugin, &id),
                    id,
                    title,
                    description,
                    default_shortcut: keymap::parse(&shortcut),
                });
            }
            Contribution::MenuItem { id, command, targets, extensions, drive_kinds, node_types, parent } => {
                self.menu_items.retain(|m| !(m.plugin == plugin && m.id == id));
                let extensions = extensions.iter().map(|e| e.trim_start_matches('.').to_lowercase()).collect();
                let plugin = plugin.to_owned();
                let item = PluginMenuItem { plugin, id, command, targets, extensions, drive_kinds, node_types, parent };
                self.menu_items.push(item);
            }
            // Kept by `super::view`, `super::ui`, `super::providers` and `super::settings`.
            _ => {}
        }
    }

    /// Removes `plugin`'s contributions with these ids.
    pub fn withdraw(&mut self, plugin: &str, ids: &[String]) {
        let gone = |p: &str, id: &str| p == plugin && ids.iter().any(|x| x == id);
        self.commands.retain(|c| !gone(&c.plugin, &c.id));
        self.menu_items.retain(|m| !gone(&m.plugin, &m.id));
    }

    /// Removes everything `plugin` contributed.
    pub fn remove_plugin(&mut self, plugin: &str) {
        self.commands.retain(|c| c.plugin != plugin);
        self.menu_items.retain(|m| m.plugin != plugin);
    }

    pub fn clear(&mut self) {
        self.commands.clear();
        self.menu_items.clear();
    }

    /// Every command, in the order the plugins registered them.
    pub fn commands(&self) -> &[PluginCommand] {
        &self.commands
    }

    pub fn command(&self, key: &str) -> Option<&PluginCommand> {
        self.commands.iter().find(|c| c.key == key)
    }

    /// The commands whose menu items belong in the context menu of `target`, each once.
    pub fn menu_commands(&self, target: MenuTarget<'_>) -> Vec<&PluginCommand> {
        self.menu_hits(target).into_iter().map(|hit| hit.command).collect()
    }

    /// The entries that belong in the context menu of `target`, with the plugins' menus they are shown in; a
    /// command once per menu. A level's background lists the entries in the order its profile names them.
    pub fn menu_hits(&self, target: MenuTarget<'_>) -> Vec<MenuHit<'_>> {
        let items: Vec<&PluginMenuItem> = match target {
            MenuTarget::LevelBackground { plugin, items } => {
                let named = |id: &String| self.menu_items.iter().find(|m| m.plugin == plugin && m.id == *id);
                items.iter().filter_map(named).filter(|m| m.targets & MENU_BACKGROUND != 0).collect()
            }
            _ => self.menu_items.iter().filter(|m| m.applies(target)).collect(),
        };
        let mut out: Vec<MenuHit<'_>> = Vec::with_capacity(items.len());
        for item in items {
            let command = self.commands.iter().find(|c| c.plugin == item.plugin && c.id == item.command);
            if let Some(command) = command
                && !out.iter().any(|h| h.command.key == command.key && h.parent == item.parent)
            {
                out.push(MenuHit { command, parent: &item.parent });
            }
        }
        out
    }

    /// The shortcut of `command` in effect: the user's (`overrides` = the settings' shortcuts), else the plugin's
    /// default unless a built-in command or an earlier plugin command has those keys.
    pub fn shortcut(&self, command: &PluginCommand, overrides: &BTreeMap<String, String>) -> Option<KeyboardShortcut> {
        if let Some(text) = overrides.get(&command.key) {
            return keymap::parse(text);
        }
        let keys = command.default_shortcut?;
        let built_in = keymap::command_for(keys).is_some() || alias_command(keys).is_some();
        let taken_by_user = overrides.values().any(|text| keymap::parse(text) == Some(keys));
        let earlier = self
            .commands
            .iter()
            .take_while(|c| c.key != command.key)
            .any(|c| !overrides.contains_key(&c.key) && c.default_shortcut == Some(keys));
        (!built_in && !taken_by_user && !earlier).then_some(keys)
    }

    /// The plugin command that `keys` run, if any.
    pub fn command_for(&self, keys: KeyboardShortcut, overrides: &BTreeMap<String, String>) -> Option<&PluginCommand> {
        self.commands.iter().find(|c| self.shortcut(c, overrides) == Some(keys))
    }
}

impl PluginMenuItem {
    fn applies(&self, target: MenuTarget<'_>) -> bool {
        match target {
            MenuTarget::Items(items) => !items.is_empty() && items.iter().all(|(path, dir)| self.takes(path, *dir)),
            // An entry a level's profile names belongs to that level only.
            MenuTarget::Background => {
                self.targets & MENU_BACKGROUND != 0 && !super::vfs::profiles::names_background(&self.plugin, &self.id)
            }
            MenuTarget::LevelBackground { .. } => false,
            MenuTarget::Dropdown(plugin) => self.targets & MENU_DROPDOWN != 0 && self.plugin == plugin,
            MenuTarget::Drive(kind) => {
                self.targets & MENU_DRIVES != 0 && (self.drive_kinds == 0 || self.drive_kinds & kind != 0)
            }
            MenuTarget::Sidebar => self.targets & MENU_SIDEBAR != 0,
            MenuTarget::OwnEntry(plugin) => self.targets & MENU_OWN_ENTRIES != 0 && self.plugin == plugin,
            MenuTarget::Nodes { plugin, types } => {
                let takes = |t: &&str| self.node_types.is_empty() || self.node_types.iter().any(|x| x == t);
                self.targets & MENU_NODES != 0 && self.plugin == plugin && !types.is_empty() && types.iter().all(takes)
            }
        }
    }

    fn takes(&self, path: &Path, dir: bool) -> bool {
        if dir {
            return self.targets & MENU_FOLDERS != 0;
        }
        self.targets & MENU_FILES != 0
            && (self.extensions.is_empty()
                || path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| self.extensions.iter().any(|x| x.eq_ignore_ascii_case(e))))
    }
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;
