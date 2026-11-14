//! filemar's Duplicate finder plugin, built on the general plugin API 0.5 only:
//!
//! - "Find duplicates" (command bar button, context menu of files, folders and a folder's background, Tools menu)
//!   searches the selected folders and files, or the shown folder, on its own thread ([`job`], [`scan`]): files of the same size, then the
//!   same checksum (XXH3-128 of the first 64 KiB), then the same bytes, compared whole.
//!   The settings (Settings → Plugins) set the smallest size, hidden items and names to skip.
//! - The result is the editable virtual folder "Duplicates" ([`view`]), grouped by the "Duplicate group" column;
//!   Delete there removes files, and the list drops what is gone. It is kept across restarts ([`saved`]).
//! - "Select duplicates …" (Edit menu, in that folder) selects every copy but one per group ([`keep`]).

mod icon;
mod job;
mod keep;
mod saved;
mod scan;
mod shared;
mod view;

use filemar_plugin_api::{
    Button, Column, Command, Dialog, DialogId, Event, Host, Icon, Invocation, ListColumn, ListRef, MenuBarItem,
    MenuBarMenu, MenuItem, MenuTargets, Plugin, ProvideRequest, Provided, ProviderKind, Select, SelectItems,
    SelectMode, View, VirtualFolder,
};
use keep::Keep;
use shared::{COLUMN, FOLDER, Shared};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread::JoinHandle;

const ICON: &str = "dupes";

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
    let targets = MenuTargets::ITEMS | MenuTargets::BACKGROUND;
    host.register_menu_item(&MenuItem { id: "find-menu", command: "find", targets, ..MenuItem::default() })?;
    host.register_menu_bar_item(&MenuBarItem { id: "find-tools", command: "find", menu: MenuBarMenu::Tools })?;
    host.register_menu_bar_item(&MenuBarItem { id: "select-edit", command: "select", menu: MenuBarMenu::Edit })?;
    let pixels = icon::pixels(32);
    host.register_icon(&Icon { id: ICON, width: 32, height: 32, rgba: &pixels, ..Icon::default() })?;
    // In the command bar; its tooltip is the command's title and description.
    host.register_button(&Button { id: "find-button", command: "find", icon: ICON, ..Button::default() })?;
    host.register_column(&Column {
        id: COLUMN,
        title: "Duplicate group",
        description: "Files with the same contents share a group",
        width: 170,
        sort: true,
        group: true,
        filter: true,
        ..Column::default()
    })?;
    host.register_virtual_folder(&VirtualFolder {
        id: FOLDER,
        title: "Duplicates",
        icon: ICON,
        folder_column: true,
        editable: true,
        sort: Some((ListColumn::Modified, false)),
        group_by: COLUMN,
        view: Some(View::Details),
        ..VirtualFolder::default()
    })?;
    shared.register_settings()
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
        let choices: Vec<&str> = labels.iter().map(String::as_str).collect();
        let (title, text) = (
            shared.text("Select duplicates", &[]),
            shared.text("Which file of each group stays unselected? Delete then removes the selected copies.", &[]),
        );
        let selected = self.last_rule.min(rules.len() - 1);
        match shared.host.show_dialog(&Dialog::Choice { title: &title, text: &text, choices: &choices, selected }) {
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
        let items = if paths.is_empty() { SelectItems::None } else { SelectItems::Paths(&paths) };
        let request =
            Select { list: ListRef::ACTIVE, folder: Some(&folder), mode: SelectMode::Replace, items, focus: None };
        let text = match shared.host.select(&request) {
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
        if let Event::Dialog { id, button, choice, .. } = *event
            && let Some((_, rules)) = self.pending.take_if(|(p, _)| *p == id)
            && button == Some(0)
            && let Some(c) = choice
            && let Some(&rule) = rules.get(c)
        {
            self.last_rule = c;
            self.select(rule);
        }
    }

    fn provide(&mut self, request: &ProvideRequest<'_>) -> Option<Provided> {
        (request.kind == ProviderKind::Folder && request.provider == FOLDER)
            .then(|| view::list(&self.shared, request.path))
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
