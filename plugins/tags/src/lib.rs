//! filemar's File tags plugin. Files and folders get colored tags that are stored in the items themselves
//! ([`attrs`]: Linux `user.xdg.tags`, Windows an NTFS stream), so they travel with renames, moves and copies:
//!
//! - "Tags …" in the context menu of files and folders adds a tag or removes it, or makes a new one ([`dialogs`]).
//! - The "Tags" column shows an item's tags in their colors, a dot in the first tag's color sits on its icon; the
//!   column sorts, groups and filters (a quick filter chip) – from the folder data the worker hands over for every
//!   folder a list shows ([`worker`]).
//! - The navigation pane section "Tags" lists every tagged item and each tag – virtual folders listed from the
//!   plugin's index ([`store`], [`views`]); their entries' menu makes, renames, recolors and deletes tags.

mod attrs;
mod dialogs;
mod jobs;
mod reread;
mod shared;
mod store;
mod views;
mod worker;

use filemar_plugin_api::{
    Column, Command, Event, Events, Host, Icon, Invocation, MenuBarItem, MenuBarMenu, MenuItem, MenuTargets, Plugin,
    ProvideRequest, Provided, ProviderKind, SidebarSection, VirtualFolder,
};
use shared::{ALL_FOLDER, COLUMN, SECTION, Shared, TAG_FOLDER, TAG_ICON};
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
    host.register_menu_item(&MenuItem {
        id: "tags-menu",
        command: "tags",
        targets: MenuTargets::ITEMS,
        ..MenuItem::default()
    })?;
    for (id, command) in [
        ("new-entry", "new-tag"),
        ("rename-entry", "rename-tag"),
        ("recolor-entry", "recolor-tag"),
        ("delete-entry", "delete-tag"),
    ] {
        host.register_menu_item(&MenuItem { id, command, targets: MenuTargets::OWN_ENTRIES, ..MenuItem::default() })?;
    }
    host.register_menu_bar_item(&MenuBarItem { id: "new-tag-tools", command: "new-tag", menu: MenuBarMenu::Tools })?;
    let pixels = shared::tag_icon(32);
    host.register_icon(&Icon { id: TAG_ICON, width: 32, height: 32, rgba: &pixels, ..Icon::default() })?;
    let column = Column {
        id: COLUMN,
        title: "Tags",
        description: "The item's tags",
        width: 140,
        sort: true,
        group: true,
        filter: true,
        ..Column::default()
    };
    host.register_column(&column)?;
    let store = shared.store();
    for tag in &store.tags {
        shared.register_tag(tag);
    }
    host.register_virtual_folder(&VirtualFolder {
        id: TAG_FOLDER,
        title: "Tags",
        icon: TAG_ICON,
        folder_column: true,
        ..VirtualFolder::default()
    })?;
    host.register_virtual_folder(&VirtualFolder {
        id: ALL_FOLDER,
        title: "All tagged items",
        icon: TAG_ICON,
        folder_column: true,
        ..VirtualFolder::default()
    })?;
    host.register_sidebar_section(&SidebarSection { id: SECTION, title: "Tags" })?;
    shared.publish_sidebar(&store);
    Ok(())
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
            &Event::Dialog { id, button, text, choice, .. } => {
                self.dialogs.answer(&self.shared, &self.worker, id, button, text, choice);
            }
            _ => {}
        }
    }

    fn provide(&mut self, request: &ProvideRequest<'_>) -> Option<Provided> {
        (request.kind == ProviderKind::Folder)
            .then(|| views::list(&self.shared, &self.worker, request.provider, request.argument, request.path))
    }
}

filemar_plugin_api::export_plugin!(Tags);
