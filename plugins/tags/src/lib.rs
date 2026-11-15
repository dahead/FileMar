//! filemar's File tags plugin. Files and folders get colored tags that are stored in the items themselves
//! ([`attrs`]: Linux `user.xdg.tags`, Windows an NTFS stream), so they travel with renames, moves and copies:
//!
//! - "Tags …" in the context menu of files and folders adds a tag or removes it, or makes a new one ([`dialogs`]).
//! - The "Tags" column shows an item's tags in their colors, a dot in the first tag's color sits on its icon; the
//!   column sorts, groups and filters (a quick filter chip) – from the folder data the worker hands over for every
//!   folder a list shows ([`worker`]).
//! - The root `tags://` and the navigation pane section "Tags" that shows its children: "All tagged items" and
//!   each tag, whose items are listed from the plugin's index ([`store`], [`views`]); the menu of these nodes
//!   makes, renames, recolors and deletes tags.

mod attrs;
mod dialogs;
mod jobs;
mod reread;
mod shared;
mod store;
mod views;
mod worker;

use filemar_plugin_api::{
    Address, Answer, Children, ChildrenRequest, Command, DescribeRequest, Description, Event, Events, Field, Host,
    Icon, Invocation, MenuBarMenu, MenuEntry, MenuPlace, NodeType, Plugin, Profile, Root, View, files,
};
use shared::{
    ALL_TYPE, COLUMN, COUNT, ITEM_TYPE, ITEMS_PROFILE, LIST_PROFILE, PATH, ROOT, ROOT_TYPE, SECTION, Shared, TAG_ICON,
};
use std::sync::Arc;
use worker::{Job, Worker};

struct Tags {
    shared: Arc<Shared>,
    dialogs: dialogs::Dialogs,
    /// Last: dropping it joins the thread while the host is still valid.
    worker: Worker,
}

/// The commands: id, title, description.
const COMMANDS: [(&str, &str, &str); 5] = [
    ("tags", "Tags …", "Add a tag to the selected items or remove it"),
    ("new-tag", "New tag …", "Make a new tag"),
    ("rename-tag", "Rename tag …", "Rename the tag in every file filemar knows to have it"),
    ("recolor-tag", "Change tag color …", ""),
    ("delete-tag", "Delete tag …", "Remove the tag from every file filemar knows to have it"),
];

fn register(shared: &Shared) -> Result<(), filemar_plugin_api::Error> {
    let host = shared.host;
    for (id, title, description) in COMMANDS {
        host.register_command(&Command { id, title, description, ..Command::default() })?;
    }
    let entry = |id, command| MenuEntry { id, command, ..MenuEntry::default() };
    host.register_menu_entry(&entry("tags-files", "tags"), MenuPlace::Files(&[]))?;
    host.register_menu_entry(&entry("tags-folders", "tags"), MenuPlace::Folders)?;
    host.register_menu_entry(&entry("new-tag-tools", "new-tag"), MenuPlace::MenuBar(MenuBarMenu::Tools))?;
    let pixels = shared::tag_icon(32);
    host.register_icon(&Icon { id: TAG_ICON, width: 32, height: 32, rgba: &pixels, ..Icon::default() })?;
    let column = Field {
        id: COLUMN,
        title: "Tags",
        description: "The item's tags",
        width: 140,
        sort: true,
        group: true,
        filter: true,
        ..Field::default()
    };
    host.register_field(&column)?;
    register_root(host)?;
    // The tagged items in the root's lists are nodes of the plugin.
    host.register_menu_entry(&entry("tags-node", "tags"), MenuPlace::Nodes(&[ITEM_TYPE]))?;
    let store = shared.store();
    for tag in &store.tags {
        shared.register_tag(tag);
    }
    host.register_node_section(SECTION, "Tags", &Address::root(ROOT))?;
    shared.publish_sidebar(&store);
    Ok(())
}

/// The root `tags://`: its node types (a tag's own comes with the tag), fields and profiles.
fn register_root(host: Host) -> Result<(), filemar_plugin_api::Error> {
    let count = Field { id: COUNT, title: "Items", kind: filemar_plugin_api::FieldKind::Number, ..Field::default() };
    host.register_field(&Field { sort: true, ..count })?;
    let path =
        Field { id: PATH, title: "Path", kind: filemar_plugin_api::FieldKind::Path, width: 320, ..Field::default() };
    host.register_field(&Field { sort: true, ..path })?;
    let container = |id, label, icon| NodeType { id, label, icon, container: true, ..NodeType::default() };
    host.register_node_type(&container(ROOT_TYPE, "Tags", TAG_ICON))?;
    host.register_node_type(&container(ALL_TYPE, "Tagged items", TAG_ICON))?;
    // A real file or folder (its value of the field `path`): filemar opens it as it is.
    host.register_node_type(&NodeType { id: ITEM_TYPE, label: "Tagged item", ..NodeType::default() })?;
    host.register_profile(&Profile {
        id: LIST_PROFILE,
        fields: &[COUNT],
        view: Some(View::Details),
        commands: &["Open", "OpenInNewTab", "OpenInNewWindow", "View(Details)", "View(List)", "Refresh"],
        menu_bar_items: &["new-tag-tools"],
        ..Profile::default()
    })?;
    // Like a folder's list, but nothing is made, pasted, renamed or deleted there: the items stay where they are.
    let left_out = ["NewFolder", "Cut", "Paste", "PasteIntoFolder", "Rename", "Delete", "DeletePermanently"];
    let commands: Vec<&str> = files::COMMANDS.iter().copied().filter(|c| !left_out.contains(c)).collect();
    host.register_profile(&Profile {
        id: ITEMS_PROFILE,
        fields: &[COLUMN, PATH],
        sort: filemar_plugin_api::abi::SORT_BY_LABEL,
        group_by: "",
        commands: &commands,
        menu_bar_items: &["new-tag-tools"],
        ..Profile::default()
    })?;
    host.register_root(&Root {
        id: ROOT,
        title: "Tags",
        icon: TAG_ICON,
        scheme: "tags",
        separator: "/",
        node_type: ROOT_TYPE,
        profile: LIST_PROFILE,
        cache: false,
    })
}

impl Plugin for Tags {
    fn load(host: Host) -> Result<Self, String> {
        let store = store::Store::load(&host.storage_dir(), |s| host.translate(s))
            .map_err(|e| format!("cannot read the tags (tags.tsv in the plugin's storage folder): {e}"))?;
        // Only the tags of the first start are written here: what was read stays as it is.
        if store.first_start
            && let Err(e) = store.save_tags()
        {
            return Err(format!("cannot write to the storage folder: {e}"));
        }
        let shared = Arc::new(Shared::new(host, store));
        register(&shared).map_err(|e| e.to_string())?;
        let worker = Worker::start(shared.clone())?;
        // Subscribing sends the folders shown right now, so the worker must exist first.
        host.subscribe(Events::FOLDER).map_err(|e| e.to_string())?;
        Ok(Tags { shared, dialogs: dialogs::Dialogs, worker })
    }

    fn invoke(&mut self, invocation: &Invocation<'_>) -> Result<(), String> {
        let selection: Vec<String> = invocation.selection().map(str::to_owned).collect();
        let shared = &self.shared;
        match invocation.command() {
            // Reads the items' tags first: on the worker.
            "tags" if !selection.is_empty() => self.worker.send(Job::Pick(selection)),
            "new-tag" => self.dialogs.new_tag(shared, Vec::new()),
            command @ ("rename-tag" | "recolor-tag" | "delete-tag") => {
                // Run from a tag's entry in the navigation pane: the entry's path names the tag.
                let Some(tag) = selection.first().and_then(|p| shared.tag_of_path(p)) else {
                    shared
                        .host
                        .show_status(&shared.host.translate("Pick one of the tags in the navigation pane."), true);
                    return Ok(());
                };
                match command {
                    "rename-tag" => self.dialogs.rename(shared, tag),
                    "recolor-tag" => self.dialogs.recolor(shared, tag),
                    _ => self.dialogs.delete(shared, tag),
                }
            }
            "tags" => {}
            other => return Err(format!("unknown command {other}")),
        }
        Ok(())
    }

    fn event(&mut self, event: &Event<'_>) {
        match event {
            Event::Folder { folder, reason, names } => {
                self.shared.remember(folder);
                let changed = *reason == filemar_plugin_api::FolderReason::Changed;
                let names = names.iter().map(|n| (*n).to_owned()).collect();
                self.worker.send(Job::Folder { folder: (*folder).to_owned(), changed, names });
            }
            &Event::Dialog { id, button, .. } => {
                let value = event.value(dialogs::VALUE).unwrap_or_default();
                self.dialogs.answer(&self.shared, &self.worker, id, button, value);
            }
            &Event::JobCancelled { job } => self.shared.cancel(job),
            _ => {}
        }
    }

    fn children(&mut self, request: &ChildrenRequest) -> Answer<Children> {
        Answer::Now(Children::Nodes(views::children(&self.shared, &self.worker, &request.node)))
    }

    fn describe(&mut self, request: &DescribeRequest) -> Answer<Description> {
        Answer::Now(views::describe(&self.shared, &request.node))
    }
}

filemar_plugin_api::export_plugin!(Tags);
