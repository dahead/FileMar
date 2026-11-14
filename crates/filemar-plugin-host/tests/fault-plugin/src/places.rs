//! API 0.4 in the fault plugin: a navigation pane section "Fault places" (the virtual folder "Text files" and the
//! plugin's storage folder, a dot in front), the virtual folder itself (every `.txt` file of the folders shown so far,
//! with the "Folder" column and its marks) and `ok` in the menu of its entries.
//!
//! API 0.5: the virtual folder is editable (delete, cut, copy, rename), sorts by the "Initial" column, groups by
//! "Fault" and shows details the first time a list shows it, and preselects the names with an "e" then; its items
//! get cell texts in "Initial".
//!
//! "All files" (for filemar's self-test, not in the navigation pane): every item of the folder the `api` call `all`
//! named, with cell texts in "Initial" and the marks of the text files.

use filemar_plugin_api::{
    Color, Error, FolderData, Host, ListColumn, MenuItem, MenuTargets, ProvideReason, Provided, SidebarEntry,
    SidebarSection, View, VirtualFolder,
};
use std::collections::BTreeSet;
use std::sync::Mutex;

/// The folders shown so far (folder events).
static SEEN: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
/// The folder "All files" lists.
static ALL: Mutex<String> = Mutex::new(String::new());

pub fn register(host: &Host) -> Result<(), Error> {
    host.register_virtual_folder(&VirtualFolder {
        id: "texts",
        title: "Text files",
        icon: "disc",
        folder_column: true,
        editable: true,
        sort: Some((ListColumn::Plugin("initial"), false)),
        group_by: "fault",
        view: Some(View::Details),
        ..VirtualFolder::default()
    })?;
    host.register_virtual_folder(&VirtualFolder {
        id: "all",
        title: "All files",
        icon: "disc",
        folder_column: true,
        view: Some(View::Details),
        ..VirtualFolder::default()
    })?;
    host.register_sidebar_section(&SidebarSection { id: "places", title: "Fault places" })?;
    let texts = host.virtual_path("texts", "");
    let storage = host.storage_dir().to_string_lossy().into_owned();
    let entries = [
        SidebarEntry {
            label: "Text files",
            path: &texts,
            tooltip: "Every text file shown so far",
            icon: "disc",
            ..Default::default()
        },
        SidebarEntry { label: "Storage", path: &storage, color: Color::rgb(0xD29922), ..Default::default() },
    ];
    host.set_sidebar_entries("places", &entries)?;
    host.register_menu_item(&MenuItem {
        id: "ok-entry",
        command: "ok",
        targets: MenuTargets::OWN_ENTRIES,
        ..MenuItem::default()
    })
}

/// The marks of a text file's name: `txt` for every one, `e` too when the name has an "e".
pub fn marks_of(name: &str) -> &'static [&'static str] {
    if name.trim_end_matches(".txt").contains('e') { &["txt", "e"] } else { &["txt"] }
}

/// The cell text of a file name in the "Initial" column: its first letter, uppercase.
pub fn initial(name: &str) -> String {
    name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default()
}

/// Remembers a shown folder; a new one makes the lists showing the virtual folder read it again.
pub fn seen(host: Host, folder: &str) {
    let new = SEEN.lock().map(|mut s| s.insert(folder.to_owned())).unwrap_or(false);
    if new {
        let _ = host.refresh(Some(&host.virtual_path("texts", "")));
    }
}

/// "All files" lists `folder` from now on; lists showing it read it again.
pub fn show_all(host: Host, folder: &str) {
    if let Ok(mut all) = ALL.lock() {
        folder.clone_into(&mut all);
    }
    let _ = host.refresh(Some(&host.virtual_path("all", "")));
}

/// The items of "All files": every item of its folder, cells for all, marks for the text files.
fn list_all(host: Host, path: &str) -> Provided {
    let folder = ALL.lock().map(|f| f.clone()).unwrap_or_default();
    let mut paths: Vec<String> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&folder) {
        paths.extend(entries.flatten().map(|e| e.path().to_string_lossy().into_owned()));
    }
    let names: Vec<&str> = paths.iter().map(|p| p.rsplit(['/', '\\']).next().unwrap_or(p)).collect();
    let initials: Vec<String> = names.iter().map(|n| initial(n)).collect();
    let cells: Vec<(&str, &str, &str)> =
        paths.iter().zip(&initials).map(|(p, i)| (p.as_str(), "initial", i.as_str())).collect();
    let marks: Vec<(&str, &str)> = paths
        .iter()
        .zip(&names)
        .filter(|(_, n)| n.ends_with(".txt"))
        .flat_map(|(p, n)| marks_of(n).iter().map(move |m| (p.as_str(), *m)))
        .collect();
    let _ = host.set_folder_data(&FolderData { folder: path, marks: &marks, status: "", cells: &cells });
    let status = format!("Fault plugin: all {} items", paths.len());
    Provided::Items { paths, status, selected: Vec::new() }
}

/// The items of the virtual folder; its marks and cells go along as folder data named by path. The first time a list
/// shows it, the names with an "e" are selected.
pub fn list(host: Host, path: &str, reason: Option<ProvideReason>) -> Provided {
    if path.starts_with(&host.virtual_path("all", "")) {
        return list_all(host, path);
    }
    let folders: Vec<String> = SEEN.lock().map(|s| s.iter().cloned().collect()).unwrap_or_default();
    let mut paths: Vec<String> = Vec::new();
    for folder in folders {
        let Ok(entries) = std::fs::read_dir(&folder) else { continue };
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().ends_with(".txt") {
                paths.push(entry.path().to_string_lossy().into_owned());
            }
        }
    }
    let names: Vec<&str> = paths.iter().map(|p| p.rsplit(['/', '\\']).next().unwrap_or(p)).collect();
    let initials: Vec<String> = names.iter().map(|n| initial(n)).collect();
    let mut marks: Vec<(&str, &str)> = Vec::new();
    let mut cells: Vec<(&str, &str, &str)> = Vec::new();
    let mut selected: Vec<String> = Vec::new();
    for ((p, name), i) in paths.iter().zip(&names).zip(&initials) {
        let own = marks_of(name);
        marks.extend(own.iter().map(|m| (p.as_str(), *m)));
        cells.push((p.as_str(), "initial", i.as_str()));
        if reason == Some(ProvideReason::First) && own.contains(&"e") {
            selected.push(p.clone());
        }
    }
    let _ = host.set_folder_data(&FolderData { folder: path, marks: &marks, status: "", cells: &cells });
    let status = format!("Fault plugin: {} text files everywhere", paths.len());
    Provided::Items { paths, status, selected }
}
