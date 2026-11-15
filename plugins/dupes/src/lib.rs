//! filemar's Duplicate finder plugin, built on the general plugin API only:
//!
//! - "Find duplicates" (command bar button, context menu of files, folders and a folder's background, Tools menu)
//!   searches the selected folders and files, or the shown folder, on its own thread ([`job`], [`scan`]): files of the same size, then the
//!   same checksum (XXH3-128 of the first 64 KiB), then the same bytes, compared whole.
//!   The settings (Settings → Plugins) set the smallest size, hidden items and names to skip.
//! - The result is the root "Duplicates" ([`view`]): its nodes stand for the real files, grouped by the "Duplicate
//!   group" field; Delete there removes files, and the list drops what is gone. It is kept across restarts
//!   ([`saved`]).
//! - "Select duplicates …" (Edit menu, in that root) selects every copy but one per group ([`keep`]).

mod icon;
mod job;
mod keep;
mod saved;
mod scan;
mod shared;
mod view;

use filemar_plugin_api::{
    Align, Answer, Button, Children, ChildrenRequest, Command, Control, ControlKind, DescribeRequest, Description,
    DialogId, Event, Field, FieldKind, Form, Host, Icon, Invocation, ListRef, MenuBarMenu, MenuEntry, MenuPlace,
    NodeType, Plugin, Profile, Role, Root, SelectIn, SelectMode, View, files,
};
use keep::Keep;
use shared::Shared;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread::JoinHandle;

const ICON: &str = "dupes";
/// The dialog's control that picks the rule; its values are indexes into the rules.
const RULE: &str = "rule";
/// filemar's commands in the root: a file manager's, but nothing is made or pasted there.
const NOT_OFFERED: [&str; 4] = ["NewFolder", "Paste", "PasteIntoFolder", "SearchSubfolders"];

/// The commands: id, title, description.
const COMMANDS: [(&str, &str, &str); 2] = [
    (
        "find",
        "Find duplicates",
        "Find files with the same contents in the selected files and folders, or in the shown folder",
    ),
    ("select", "Select duplicates …", "Select every copy but one in each group of duplicates"),
];

struct Dupes {
    shared: Arc<Shared>,
    /// The open "Select duplicates" dialog and its rules in the order of its choices.
    pending: Option<(DialogId, Vec<Keep>)>,
    /// The rule picked last (preselected next time).
    last_rule: usize,
    search: Option<JoinHandle<()>>,
}

fn register(shared: &Shared) -> Result<(), filemar_plugin_api::Error> {
    let host = shared.host;
    for (id, title, description) in COMMANDS {
        host.register_command(&Command { id, title, description, ..Command::default() })?;
    }
    let places = [("find-files", MenuPlace::Files(&[])), ("find-folders", MenuPlace::Folders)];
    for (id, place) in places.into_iter().chain([("find-background", MenuPlace::Background)]) {
        host.register_menu_entry(&MenuEntry { id, command: "find", ..MenuEntry::default() }, place)?;
    }
    let entry = |id, command| MenuEntry { id, command, ..MenuEntry::default() };
    host.register_menu_entry(&entry("find-tools", "find"), MenuPlace::MenuBar(MenuBarMenu::Tools))?;
    host.register_menu_entry(&entry("select-edit", "select"), MenuPlace::MenuBar(MenuBarMenu::Edit))?;
    let pixels = icon::pixels(32);
    host.register_icon(&Icon { id: ICON, width: 32, height: 32, rgba: &pixels, ..Icon::default() })?;
    // In the command bar; its tooltip is the command's title and description.
    host.register_button(&Button { id: "find-button", command: "find", icon: ICON, ..Button::default() })?;
    register_root(host)?;
    shared.register_settings()
}

/// The root of the result: its node types, fields and profile.
fn register_root(host: Host) -> Result<(), filemar_plugin_api::Error> {
    let field = |id, title, kind| Field { id, title, kind, sort: true, ..Field::default() };
    host.register_field(&Field {
        description: "Files with the same contents share a group",
        width: 170,
        group: true,
        filter: true,
        ..field(view::GROUP, "Duplicate group", FieldKind::Text)
    })?;
    host.register_field(&Field { align: Align::Right, ..field(view::SIZE, "Size", FieldKind::Size) })?;
    host.register_field(&field(view::MODIFIED, "Modified", FieldKind::Time))?;
    host.register_field(&Field { width: 320, ..field(view::PATH, "Path", FieldKind::Path) })?;
    let result = NodeType { id: view::RESULT_TYPE, label: "Duplicates", container: true, ..NodeType::default() };
    host.register_node_type(&result)?;
    // A file to filemar: its path is the real file, which filemar opens, deletes, renames and moves itself.
    host.register_node_type(&NodeType {
        id: view::COPY_TYPE,
        label: "Duplicate",
        role: Role::File,
        can_delete: true,
        can_rename: true,
        can_move: true,
        ..NodeType::default()
    })?;
    let commands: Vec<&str> = files::COMMANDS.iter().copied().filter(|c| !NOT_OFFERED.contains(c)).collect();
    host.register_profile(&Profile {
        id: view::PROFILE,
        fields: &view::FIELDS,
        sort: view::MODIFIED,
        group_by: view::GROUP,
        view: Some(View::Details),
        commands: &commands,
        buttons: &["find-button"],
        menu_bar_items: &["find-tools", "select-edit"],
        ..Profile::default()
    })?;
    host.register_root(&Root {
        id: view::ROOT,
        title: "Duplicates",
        icon: ICON,
        scheme: "dupes",
        separator: "/",
        node_type: view::RESULT_TYPE,
        profile: view::PROFILE,
        cache: false,
    })
}

impl Dupes {
    /// What "Find duplicates" searches: the selection, else the shown folder (not a virtual one).
    fn roots(invocation: &Invocation<'_>) -> Vec<String> {
        let selection: Vec<String> = invocation.selection().map(str::to_owned).collect();
        if !selection.is_empty() {
            return selection;
        }
        let folder = invocation.folder();
        // (Whether it is a folder shows in the search: no look at the disk on the plugin's thread.)
        if Path::new(folder).is_absolute() { vec![folder.to_owned()] } else { Vec::new() }
    }

    fn find(&mut self, invocation: &Invocation<'_>) {
        let roots = Self::roots(invocation);
        if roots.is_empty() {
            let text = self.shared.text("Pick the folders to search for duplicates.", &[]);
            self.shared.host.show_status(&text, true);
            return;
        }
        if let Some(thread) = job::start(&self.shared, roots) {
            // The last search ended, or `start` would have refused.
            if let Some(old) = self.search.replace(thread) {
                let _ = old.join();
            }
        }
    }

    fn ask_rule(&mut self, invocation: &Invocation<'_>) {
        let shared = &self.shared;
        let roots = match shared.saved().as_ref() {
            Some(saved) if invocation.folder() == shared.folder() && saved.groups.iter().any(|g| g.listed()) => {
                saved.roots.clone()
            }
            _ => {
                let text = shared.text("This works in the Duplicates folder that “Find duplicates” opens.", &[]);
                shared.host.show_status(&text, true);
                return;
            }
        };
        let rules = keep::rules(roots.len());
        let labels: Vec<String> = rules
            .iter()
            .map(|rule| match *rule {
                Keep::Oldest => shared.text("Keep the oldest file of each group", &[]),
                Keep::Newest => shared.text("Keep the newest file of each group", &[]),
                Keep::ShortestPath => shared.text("Keep the file with the shortest path", &[]),
                Keep::InRoot(r) => shared.text("Keep the files in “{}”", &[&roots[r]]),
            })
            .collect();
        let values: Vec<String> = (0..labels.len()).map(|i| i.to_string()).collect();
        let choices: Vec<(&str, &str)> = values.iter().zip(&labels).map(|(v, l)| (v.as_str(), l.as_str())).collect();
        let (title, text) = (
            shared.text("Select duplicates", &[]),
            shared.text("Which file of each group stays unselected? Delete then removes the selected copies.", &[]),
        );
        let selected = self.last_rule.min(rules.len() - 1).to_string();
        let rule = Control { id: RULE, kind: ControlKind::Choice(&choices), value: &selected, ..Control::default() };
        match shared.host.show_form(&Form { title: &title, text: &text, controls: &[rule], ..Form::default() }) {
            Ok(id) => self.pending = Some((id, rules)),
            Err(e) => shared.host.warn(&format!("cannot show the dialog: {e}")),
        }
    }

    fn select(&mut self, rule: Keep) {
        let shared = &self.shared;
        let folder = shared.folder();
        let picked: Vec<String> = match shared.saved().as_ref() {
            Some(saved) => keep::pick(&saved.groups, &saved.roots, rule).into_iter().map(str::to_owned).collect(),
            None => return,
        };
        let paths: Vec<&str> = picked.iter().map(String::as_str).collect();
        let within = SelectIn { list: ListRef::ACTIVE, folder: Some(&folder), mode: SelectMode::Replace };
        let selected = match paths.is_empty() {
            true => shared.host.select_none(&within.list).map(|()| 0),
            false => shared.host.select_items(&within, &paths, None),
        };
        let text = match selected {
            Ok(n) => shared.count(n as usize, "Selected 1 copy", "Selected {} copies", &[]),
            Err(e) => {
                shared.host.warn(&format!("cannot select the copies: {e}"));
                shared.text("The Duplicates folder is not shown any more.", &[])
            }
        };
        shared.host.show_status(&text, false);
    }
}

impl Plugin for Dupes {
    fn load(host: Host) -> Result<Self, String> {
        let shared = Arc::new(Shared::new(host));
        register(&shared).map_err(|e| e.to_string())?;
        Ok(Dupes { shared, pending: None, last_rule: 0, search: None })
    }

    fn invoke(&mut self, invocation: &Invocation<'_>) -> Result<(), String> {
        match invocation.command() {
            "find" => self.find(invocation),
            "select" => self.ask_rule(invocation),
            other => return Err(format!("unknown command {other}")),
        }
        Ok(())
    }

    fn event(&mut self, event: &Event<'_>) {
        match *event {
            Event::JobCancelled { job } => self.shared.cancel(job),
            Event::Dialog { id, button, .. } => {
                if let Some((_, rules)) = self.pending.take_if(|(p, _)| *p == id)
                    && button == Some(0)
                    && let Some(c) = event.value(RULE).and_then(|v| v.parse::<usize>().ok())
                    && let Some(&rule) = rules.get(c)
                {
                    self.last_rule = c;
                    self.select(rule);
                }
            }
            _ => {}
        }
    }

    fn children(&mut self, request: &ChildrenRequest) -> Answer<Children> {
        if request.node.root != view::ROOT || !request.node.chain.is_empty() {
            return Answer::Now(Children::Nodes(Vec::new()));
        }
        let nodes = self.shared.saved().as_ref().map(|saved| view::nodes(&self.shared, saved)).unwrap_or_default();
        view::check_later(&self.shared);
        Answer::Now(Children::Nodes(nodes))
    }

    fn describe(&mut self, request: &DescribeRequest) -> Answer<Description> {
        if request.node.root != view::ROOT || !request.node.chain.is_empty() {
            return Answer::Now(Description::default());
        }
        Answer::Now(view::describe(&self.shared, self.shared.saved().as_ref()))
    }
}

impl Drop for Dupes {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.search.take() {
            let _ = thread.join();
        }
        let checker = self.shared.checker().take();
        if let Some(thread) = checker {
            let _ = thread.join();
        }
    }
}

filemar_plugin_api::export_plugin!(Dupes);
