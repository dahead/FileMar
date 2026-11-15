//! The fault plugin's roots: a navigation pane section "Fault places" that shows the children of the root `places`
//! – "Text files", every `.txt` file of the folders shown so far as nodes that stand for the real files, with the
//! "Fault" and "Initial" values and the marks of the text files; they can be deleted, renamed and cut (their type
//! allows it), the level sorts by "Initial", groups by "Fault" and shows details the first time a list shows it, and
//! preselects the names with an "e" then – and `ok` in the menu of "Text files".
//!
//! The root `all` (for filemar's self-test, not in the navigation pane): every item of the folder the `api` call
//! `all` named, with its initial and the marks of the text files.

use filemar_plugin_api::{
    Address, Answer, Children, ChildrenRequest, DescribeRequest, Description, Error, Host, MenuEntry, MenuPlace, Node,
    NodeType, Profile, Role, Root, Value, View, files,
};
use std::collections::BTreeSet;
use std::sync::Mutex;

/// The folders shown so far (folder events).
static SEEN: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
/// The folder "All files" lists.
static ALL: Mutex<String> = Mutex::new(String::new());

/// The roots, and the container of the text files below `places`.
pub const PLACES: &str = "places";
pub const ALL_ROOT: &str = "all";
pub const TEXTS: &str = "texts";

pub fn register(host: &Host) -> Result<(), Error> {
    let container = |id, label| NodeType { id, label, icon: "disc", container: true, ..NodeType::default() };
    host.register_node_type(&container("places-root", "Fault places"))?;
    host.register_node_type(&container("texts", "Text files"))?;
    host.register_node_type(&container("all-root", "All files"))?;
    // Real files: filemar deletes, renames and moves the text files itself.
    let text = NodeType {
        id: "text",
        label: "Text file",
        role: Role::File,
        can_delete: true,
        can_rename: true,
        can_move: true,
        ..NodeType::default()
    };
    host.register_node_type(&text)?;
    host.register_node_type(&NodeType { id: "item", label: "Item", role: Role::File, ..NodeType::default() })?;
    let left_out = ["NewFolder", "Paste", "PasteIntoFolder", "SearchSubfolders"];
    let commands: Vec<&str> = files::COMMANDS.iter().copied().filter(|c| !left_out.contains(c)).collect();
    host.register_profile(&Profile { id: "places-view", commands: &["Open", "Refresh"], ..Profile::default() })?;
    host.register_profile(&Profile {
        id: "texts-view",
        fields: &["fault", "initial", "path"],
        sort: "initial",
        group_by: "fault",
        view: Some(View::Details),
        commands: &commands,
        ..Profile::default()
    })?;
    let all = Profile { id: "all-view", fields: &["initial", "path"], view: Some(View::Details), ..Profile::default() };
    host.register_profile(&Profile { commands: &commands, ..all })?;
    let root = |id, title, node_type, profile| Root {
        id,
        title,
        icon: "disc",
        scheme: id,
        separator: "/",
        node_type,
        profile,
        cache: false,
    };
    host.register_root(&Root { scheme: "fault-places", ..root(PLACES, "Fault places", "places-root", "places-view") })?;
    host.register_root(&Root { scheme: "fault-all", ..root(ALL_ROOT, "All files", "all-root", "all-view") })?;
    host.register_node_section("fault-places", "Fault places", &Address::root(PLACES))?;
    host.register_menu_entry(
        &MenuEntry { id: "ok-entry", command: "ok", ..MenuEntry::default() },
        MenuPlace::Nodes(&["texts"]),
    )
}

/// The marks of a text file's name: `txt` for every one, `e` too when the name has an "e".
pub fn marks_of(name: &str) -> &'static [&'static str] {
    if name.trim_end_matches(".txt").contains('e') { &["txt", "e"] } else { &["txt"] }
}

/// The text of a mark in the "Fault" column.
fn mark_text(mark: &str) -> &'static str {
    if mark == "e" { "E" } else { "T" }
}

/// The value of a file name in the "Initial" column: its first letter, uppercase.
pub fn initial(name: &str) -> String {
    name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default()
}

/// The path of "Text files".
pub fn texts_path(host: Host) -> String {
    host.node_path(&Address::root(PLACES).child(TEXTS)).unwrap_or_default()
}

/// Remembers a shown folder; a new one makes the lists showing "Text files" read it again.
pub fn seen(host: Host, folder: &str) {
    let new = SEEN.lock().map(|mut s| s.insert(folder.to_owned())).unwrap_or(false);
    if new {
        let _ = host.refresh(Some(&texts_path(host)));
    }
}

/// "All files" lists `folder` from now on; lists showing it read it again.
pub fn show_all(host: Host, folder: &str) {
    if let Ok(mut all) = ALL.lock() {
        folder.clone_into(&mut all);
    }
    let _ = host.refresh(Some(&host.node_path(&Address::root(ALL_ROOT)).unwrap_or_default()));
}

fn name_of(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// The text files of the folders shown so far.
fn text_files() -> Vec<String> {
    let folders: Vec<String> = SEEN.lock().map(|s| s.iter().cloned().collect()).unwrap_or_default();
    let mut paths = Vec::new();
    for folder in folders {
        let Ok(entries) = std::fs::read_dir(&folder) else { continue };
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().ends_with(".txt") {
                paths.push(entry.path().to_string_lossy().into_owned());
            }
        }
    }
    paths
}

/// The marks of the text files among `paths`, named by their full paths.
fn marks(paths: &[String]) -> Vec<(&str, &str)> {
    paths
        .iter()
        .filter(|p| p.ends_with(".txt"))
        .flat_map(|p| marks_of(name_of(p)).iter().map(move |m| (p.as_str(), *m)))
        .collect()
}

pub fn children(host: Host, request: &ChildrenRequest) -> Answer<Children> {
    let node = &request.node;
    let nodes = match (node.root.as_str(), node.chain.as_slice()) {
        (PLACES, []) => vec![Node { label: "Text files".into(), ..Node::new("texts", TEXTS) }],
        (PLACES, [texts]) if texts == TEXTS => {
            let paths = text_files();
            let nodes = paths
                .iter()
                .map(|p| {
                    let name = name_of(p);
                    let fault: Vec<&str> = marks_of(name).iter().map(|m| mark_text(m)).collect();
                    let values = [Value::from(fault.join(", ")), Value::from(initial(name)), Value::from(p.as_str())];
                    Node { label: name.to_owned(), ..Node::new("text", p.clone()).with(values) }
                })
                .collect();
            let _ = host.set_item_marks(&texts_path(host), &marks(&paths));
            nodes
        }
        (ALL_ROOT, []) => {
            let folder = ALL.lock().map(|f| f.clone()).unwrap_or_default();
            let paths: Vec<String> = std::fs::read_dir(&folder)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path().to_string_lossy().into_owned())
                .collect();
            let all = host.node_path(&Address::root(ALL_ROOT)).unwrap_or_default();
            let _ = host.set_item_marks(&all, &marks(&paths));
            // Named by their names: they lie in one folder.
            paths
                .iter()
                .map(|p| {
                    let name = name_of(p);
                    Node::new("item", name).with([Value::from(initial(name)), Value::from(p.as_str())])
                })
                .collect()
        }
        _ => Vec::new(),
    };
    Answer::Now(Children::Nodes(nodes))
}

pub fn describe(host: Host, request: &DescribeRequest) -> Answer<Description> {
    let node = &request.node;
    Answer::Now(match (node.root.as_str(), node.chain.as_slice()) {
        // The names with an "e" are selected when a list shows it for the first time (by their nodes' paths).
        (PLACES, [texts]) if texts == TEXTS => {
            let paths = text_files();
            let level = Address::root(PLACES).child(TEXTS);
            // The nodes are named by the files' full paths (names repeat across folders).
            let selected = paths
                .iter()
                .filter(|p| marks_of(name_of(p)).contains(&"e"))
                .filter_map(|p| host.node_path(&level.child(p)).ok())
                .collect();
            let status = format!("Fault plugin: {} text files everywhere", paths.len());
            Description {
                title: "Text files".into(),
                status,
                profile: "texts-view".into(),
                selected,
                ..Description::default()
            }
        }
        (ALL_ROOT, []) => {
            let folder = ALL.lock().map(|f| f.clone()).unwrap_or_default();
            let n = std::fs::read_dir(&folder).map_or(0, Iterator::count);
            Description { status: format!("Fault plugin: all {n} items"), ..Description::default() }
        }
        _ => Description::default(),
    })
}
