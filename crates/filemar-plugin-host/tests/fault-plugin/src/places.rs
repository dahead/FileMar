//! API 0.4 in the fault plugin: a navigation pane section "Fault places" (the virtual folder "Text files" and the
//! plugin's storage folder, a dot in front), the virtual folder itself (every `.txt` file of the folders shown so far,
//! with the "Folder" column and its marks) and `ok` in the menu of its entries.

use filemar_plugin_api::{
    Color, Error, FolderData, Host, MenuItem, MenuTargets, Provided, SidebarEntry, SidebarSection, VirtualFolder,
};
use std::collections::BTreeSet;
use std::sync::Mutex;

/// The folders shown so far (folder events).
static SEEN: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

pub fn register(host: &Host) -> Result<(), Error> {
    host.register_virtual_folder(&VirtualFolder {
        id: "texts",
        title: "Text files",
        icon: "disc",
        folder_column: true,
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

/// Remembers a shown folder; a new one makes the lists showing the virtual folder read it again.
pub fn seen(host: Host, folder: &str) {
    let new = SEEN.lock().map(|mut s| s.insert(folder.to_owned())).unwrap_or(false);
    if new {
        let _ = host.refresh(Some(&host.virtual_path("texts", "")));
    }
}

/// The items of the virtual folder; its marks go along as folder data named by path.
pub fn list(host: Host, path: &str) -> Provided {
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
    let mut marks: Vec<(&str, &str)> = Vec::new();
    for p in &paths {
        let name = p.rsplit(['/', '\\']).next().unwrap_or(p);
        marks.extend(marks_of(name).iter().map(|m| (p.as_str(), *m)));
    }
    let _ = host.set_folder_data(&FolderData { folder: path, marks: &marks, status: "", cells: &[] });
    let status = format!("Fault plugin: {} text files everywhere", paths.len());
    Provided::Items { paths, status, selected: Vec::new() }
}
