//! Tests of the plugins' commands and context menu entries.

use super::*;

fn command(id: &str, shortcut: &str) -> Contribution {
    Contribution::Command { id: id.into(), title: id.into(), description: String::new(), shortcut: shortcut.into() }
}

fn item(id: &str, command: &str, targets: u32, extensions: &[&str]) -> Contribution {
    let extensions = extensions.iter().map(|e| e.to_string()).collect();
    let node_types = Vec::new();
    let (id, command, parent) = (id.into(), command.into(), String::new());
    Contribution::MenuItem { id, command, targets, extensions, drive_kinds: 0, node_types, parent }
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
        parent: String::new(),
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
        parent: String::new(),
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
