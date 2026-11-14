//! 26.11: a root whose plugin decides filemar's UI around it – `ui` with the scheme `memui` and the separator `/`:
//!
//! - node types: `ui-root` (the root, creates nothing) and `ui-table` (a node of the plugin's own, no
//!   capabilities); the top holds the tables `t1` and `t2`;
//! - the profile `ui-level` offers only Copy, Refresh, Details, Properties and the favorite commands; it takes
//!   over New ("New share", command `ui-new`) and Delete ("Drop table", `ui-drop`); it shows the button
//!   `ui-button` (runs `ui-run`, drop-down `ui-actions`) and the drop-down-only button `ui-more`, the menu bar
//!   entry `ui-mb` in Tools ▸ Export, the background entry `ui-bg` and the status bar item `ui-status`; no counts;
//! - menus: `ui-export` ("Export"), `ui-text` ("Text", inside Export) and `ui-actions` ("Actions");
//! - the node entries `ui-e-csv` (Export ▸ CSV) and `ui-e-txt` (Export ▸ Text ▸ TXT) for tables, the drop-down entry
//!   `ui-dd` in Actions;
//! - a global button `ui-global` and status item `ui-global-status`, which no profile names (shown elsewhere only).
//!
//! Every command run is logged to `events.txt` as `ui <command> <folder chain> <selected ids>`.

use crate::fs::log;
use filemar_plugin_api::{
    Answer, Button, Children, ChildrenRequest, Command, Error, Host, Invocation, Menu, MenuBarMenu, MenuEntry,
    MenuPlace, Node, NodeType, Profile, Root, StatusItem, Takeover,
};

pub const ROOT: &str = "ui";

const COMMANDS: &[(&str, &str)] = &[
    ("ui-new", "UI new"),
    ("ui-drop", "UI drop"),
    ("ui-run", "UI run"),
    ("ui-csv", "CSV"),
    ("ui-txt", "TXT"),
    ("ui-mbcmd", "UI menu bar"),
    ("ui-bgcmd", "UI background"),
    ("ui-ddcmd", "UI drop-down"),
];

pub fn register(host: &Host) -> Result<(), Error> {
    for (id, title) in COMMANDS {
        host.register_command(&Command { id, title, ..Command::default() })?;
    }
    host.register_node_type(&NodeType { id: "ui-root", label: "Server", container: true, ..NodeType::default() })?;
    host.register_node_type(&NodeType { id: "ui-table", label: "Table", ..NodeType::default() })?;
    let menu = |id, title, parent| Menu { id, title, parent };
    host.register_menu(&menu("ui-export", "Export", ""))?;
    host.register_menu(&menu("ui-text", "Text", "ui-export"))?;
    host.register_menu(&menu("ui-actions", "Actions", ""))?;
    let entry = |id, command, parent| MenuEntry { id, command, parent };
    host.register_menu_entry(&entry("ui-e-csv", "ui-csv", "ui-export"), MenuPlace::Nodes(&["ui-table"]))?;
    host.register_menu_entry(&entry("ui-e-txt", "ui-txt", "ui-text"), MenuPlace::Nodes(&["ui-table"]))?;
    host.register_menu_entry(&entry("ui-dd", "ui-ddcmd", "ui-actions"), MenuPlace::Dropdown)?;
    let tools = MenuPlace::MenuBar(MenuBarMenu::Tools);
    host.register_menu_entry(&entry("ui-mb", "ui-mbcmd", "ui-export"), tools)?;
    host.register_menu_entry(&entry("ui-bg", "ui-bgcmd", ""), MenuPlace::Background)?;
    let button = Button { id: "ui-button", command: "ui-run", label: "Run", menu: "ui-actions", ..Button::default() };
    host.register_button(&button)?;
    host.register_button(&Button { id: "ui-more", label: "More", menu: "ui-actions", ..Button::default() })?;
    host.register_button(&Button { id: "ui-global", command: "ui-run", label: "Global", ..Button::default() })?;
    host.register_status_item(&StatusItem { id: "ui-status", text: "UI level", ..StatusItem::default() })?;
    host.register_status_item(&StatusItem { id: "ui-global-status", text: "UI global", ..StatusItem::default() })?;
    let takeovers = [
        Takeover { command: "NewFolder", run: "ui-new", title: "New share" },
        Takeover { command: "Delete", run: "ui-drop", title: "Drop table" },
    ];
    let commands = ["Copy", "Refresh", "View(Details)", "Properties", "AddToFavorites", "RemoveFromFavorites"];
    host.register_profile(&Profile {
        id: "ui-level",
        commands: &[&commands[..], &["ToggleFavorite"]].concat(),
        takeovers: &takeovers,
        buttons: &["ui-button", "ui-more"],
        menu_bar_items: &["ui-mb"],
        background_items: &["ui-bg"],
        status_items: &["ui-status"],
        ..Profile::default()
    })?;
    host.register_root(&Root {
        id: ROOT,
        title: "UI",
        scheme: "memui",
        separator: "/",
        node_type: "ui-root",
        profile: "ui-level",
        ..Root::default()
    })
}

pub fn children(request: &ChildrenRequest) -> Answer<Children> {
    match request.node.chain.as_slice() {
        [] => Answer::Now(Children::Nodes(vec![Node::new("ui-table", "t1"), Node::new("ui-table", "t2")])),
        _ => Answer::Error("No such server".into()),
    }
}

/// Logs a command of this root; false for other commands.
pub fn invoke(host: &Host, invocation: &Invocation<'_>) -> bool {
    let command = invocation.command();
    if !COMMANDS.iter().any(|(id, _)| *id == command) {
        return false;
    }
    let chain = |path: &str| host.node_address(path).map(|a| a.chain.join("|")).unwrap_or_else(|| "-".into());
    let selected: Vec<String> = invocation.selection().map(chain).collect();
    log(host, &format!("ui {command} {} {}", chain(invocation.folder()), selected.join(",")));
    true
}
