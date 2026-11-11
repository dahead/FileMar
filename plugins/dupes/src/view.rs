//! The virtual folder `::Plugin:dupes/result`: every file of the last result, each group named in the "Duplicate
//! group" column ("Group 3 · 2 × 1.5 MB"), which the folder groups by – groups numbered by the space they waste,
//! so the most wasteful come first. Before listing, files that are gone drop out (also after a Delete in it).

use crate::shared::{COLUMN, Shared};
use filemar_plugin_api::{FolderData, Provided};

pub fn list(shared: &Shared, path: &str) -> Provided {
    let mut guard = shared.saved();
    let Some(saved) = guard.as_mut() else {
        let _ = shared.host.clear_folder_data(Some(path));
        let status = shared.text("No search yet: “Find duplicates” is in the command bar and the context menu.", &[]);
        return Provided::Items { paths: Vec::new(), status, selected: Vec::new() };
    };
    if saved.prune() {
        shared.store(saved);
    }
    let labels: Vec<String> = saved
        .groups
        .iter()
        .enumerate()
        .map(|(k, g)| {
            let (k, n, size) = ((k + 1).to_string(), g.files.len().to_string(), shared.size(g.size));
            shared.text("Group {} · {} × {}", &[&k, &n, &size])
        })
        .collect();
    let cells: Vec<(&str, &str, &str)> = saved
        .groups
        .iter()
        .zip(&labels)
        .flat_map(|(g, label)| g.files.iter().map(move |f| (f.path.as_str(), COLUMN, label.as_str())))
        .collect();
    let paths: Vec<String> = cells.iter().map(|(p, _, _)| (*p).to_owned()).collect();
    let status = if saved.groups.is_empty() {
        shared.count(saved.files, "No duplicates left among 1 file", "No duplicates left among {} files", &[])
    } else {
        let groups = shared.count(saved.groups.len(), "1 group of duplicates", "{} groups of duplicates", &[]);
        let freed = shared.size(saved.wasted());
        shared.text("{} · {} can be freed · Edit → Select duplicates … picks the copies to delete", &[&groups, &freed])
    };
    let data = FolderData { folder: path, marks: &[], cells: &cells, status: "" };
    if let Err(e) = shared.host.set_folder_data(&data) {
        shared.host.warn(&format!("cannot hand over the duplicate groups: {e}"));
    }
    Provided::Items { paths, status, selected: Vec::new() }
}
