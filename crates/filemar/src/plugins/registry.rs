//! What the running plugins contributed: their commands and context menu items. The menus, the command palette and
//! the keyboard look them up here; nothing is asked of a plugin until one of its commands runs.

use crate::commands::key::KeyboardShortcut;
use crate::commands::{alias_command, keymap};
use filemar_plugin_api::abi::{MENU_BACKGROUND, MENU_DRIVES, MENU_FILES, MENU_FOLDERS, MENU_OWN_ENTRIES, MENU_SIDEBAR};
use filemar_plugin_host::client::{Contribution, MENU_NODES};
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
            Contribution::MenuItem { id, command, targets, extensions, drive_kinds, node_types } => {
                self.menu_items.retain(|m| !(m.plugin == plugin && m.id == id));
                let extensions = extensions.iter().map(|e| e.trim_start_matches('.').to_lowercase()).collect();
                let plugin = plugin.to_owned();
                let item = PluginMenuItem { plugin, id, command, targets, extensions, drive_kinds, node_types };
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
        let mut out: Vec<&PluginCommand> = Vec::new();
        for item in self.menu_items.iter().filter(|m| m.applies(target)) {
            let command = self.commands.iter().find(|c| c.plugin == item.plugin && c.id == item.command);
            if let Some(command) = command
                && !out.iter().any(|c| c.key == command.key)
            {
                out.push(command);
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
            MenuTarget::Background => self.targets & MENU_BACKGROUND != 0,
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
mod tests {
    use super::*;

    fn command(id: &str, shortcut: &str) -> Contribution {
        Contribution::Command { id: id.into(), title: id.into(), description: String::new(), shortcut: shortcut.into() }
    }

    fn item(id: &str, command: &str, targets: u32, extensions: &[&str]) -> Contribution {
        let extensions = extensions.iter().map(|e| e.to_string()).collect();
        let node_types = Vec::new();
        let (id, command) = (id.into(), command.into());
        Contribution::MenuItem { id, command, targets, extensions, drive_kinds: 0, node_types }
    }

    fn sample() -> Contributions {
        let mut c = Contributions::default();
        c.add("tags", command("tag", "ctrl-alt-g"));
        c.add("tags", item("tag-menu", "tag", MENU_FILES | MENU_FOLDERS, &[]));
        c.add("md", command("render", ""));
        c.add("md", item("render-menu", "render", MENU_FILES, &["MD", ".markdown"]));
        c
    }

    fn titles(c: &Contributions, target: MenuTarget<'_>) -> Vec<String> {
        c.menu_commands(target).into_iter().map(|c| c.title.clone()).collect()
    }

    #[test]
    fn extension_filter_needs_every_file_to_match() {
        let c = sample();
        let notes = [(PathBuf::from("/a/notes.md"), false), (PathBuf::from("/a/b.Markdown"), false)];
        assert_eq!(titles(&c, MenuTarget::Items(&notes)), ["tag", "render"]);
        let mixed = [(PathBuf::from("/a/notes.md"), false), (PathBuf::from("/a/x.txt"), false)];
        assert_eq!(titles(&c, MenuTarget::Items(&mixed)), ["tag"]);
    }

    #[test]
    fn folders_need_the_folder_target() {
        let c = sample();
        let folder = [(PathBuf::from("/a/docs.md"), true)];
        assert_eq!(titles(&c, MenuTarget::Items(&folder)), ["tag"]);
        assert!(titles(&c, MenuTarget::Background).is_empty());
    }

    #[test]
    fn node_entries_are_for_their_plugins_nodes_of_their_types() {
        let mut c = sample();
        c.add("db", command("drop", ""));
        let entry = |id: &str, node_types: &[&str]| Contribution::MenuItem {
            id: id.into(),
            command: "drop".into(),
            targets: MENU_NODES,
            extensions: Vec::new(),
            drive_kinds: 0,
            node_types: node_types.iter().map(|t| t.to_string()).collect(),
        };
        c.add("db", entry("drop-table", &["table"]));
        let nodes = |plugin, types| MenuTarget::Nodes { plugin, types };
        assert_eq!(titles(&c, nodes("db", &["table", "table"])), ["drop"]);
        assert!(titles(&c, nodes("db", &["table", "view"])).is_empty(), "a node of another type");
        assert!(titles(&c, nodes("other", &["table"])).is_empty(), "another plugin's nodes");
        assert!(titles(&c, nodes("db", &[])).is_empty(), "no node");
        c.add("db", entry("drop-any", &[]));
        assert_eq!(titles(&c, nodes("db", &["view"])), ["drop"]);
    }

    #[test]
    fn drive_entries_can_ask_for_a_drive_kind() {
        use filemar_plugin_api::abi::{DRIVE_FIXED, DRIVE_OPTICAL};
        let mut c = sample();
        c.add("bd", command("play", ""));
        let play = Contribution::MenuItem {
            id: "play-menu".into(),
            command: "play".into(),
            targets: MENU_DRIVES,
            extensions: Vec::new(),
            drive_kinds: DRIVE_OPTICAL,
            node_types: Vec::new(),
        };
        c.add("bd", play);
        assert_eq!(titles(&c, MenuTarget::Drive(DRIVE_OPTICAL)), ["play"]);
        assert!(titles(&c, MenuTarget::Drive(DRIVE_FIXED)).is_empty());
        assert!(titles(&c, MenuTarget::Drive(0)).is_empty(), "a drive of unknown kind");
    }

    #[test]
    fn withdrawing_a_command_keeps_other_plugins() {
        let mut c = sample();
        c.withdraw("tags", &["tag".into(), "tag-menu".into()]);
        assert_eq!(c.commands().len(), 1);
        assert_eq!(c.command("plugin.md.render").map(|c| c.id.as_str()), Some("render"));
    }

    #[test]
    fn re_registering_replaces_the_command() {
        let mut c = sample();
        c.add("tags", command("tag", ""));
        assert_eq!(c.commands().iter().filter(|x| x.plugin == "tags").count(), 1);
    }

    #[test]
    fn user_shortcut_wins_and_built_in_keys_stay_built_in() {
        let mut c = sample();
        let tag = c.command("plugin.tags.tag").unwrap().clone();
        let none = BTreeMap::new();
        assert_eq!(c.shortcut(&tag, &none), keymap::parse("ctrl-alt-g"));
        let user = BTreeMap::from([("plugin.tags.tag".to_owned(), "ctrl-alt-j".to_owned())]);
        assert_eq!(c.shortcut(&tag, &user), keymap::parse("ctrl-alt-j"));
        // Ctrl+T is "New tab".
        c.add("tags", command("tab", "ctrl-t"));
        let tab = c.command("plugin.tags.tab").unwrap().clone();
        assert_eq!(c.shortcut(&tab, &none), None);
    }

    #[test]
    fn the_first_plugin_keeps_a_shared_default() {
        let mut c = sample();
        c.add("md", command("other", "ctrl-alt-g"));
        let keys = keymap::parse("ctrl-alt-g").unwrap();
        assert_eq!(c.command_for(keys, &BTreeMap::new()).map(|c| c.key.as_str()), Some("plugin.tags.tag"));
    }
}
