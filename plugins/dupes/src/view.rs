//! The virtual folder `::Plugin:dupes/result`: every file of the last result, each group named in the "Duplicate
//! group" column ("Group 3 · 2 × 1.5 MB"), which the folder groups by – groups numbered by the space they waste,
//! so the most wasteful come first. Listing touches no file (it runs on the plugin's thread, inside a call filemar
//! waits for): a thread looks at the files afterwards ([`check_later`]), and when some are gone or changed – also
//! after a Delete in the folder – the result follows and the folder is listed again.

use crate::saved::look;
use crate::shared::{COLUMN, Shared};
use filemar_plugin_api::{FolderData, Provided};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;

pub fn list(shared: &Arc<Shared>, path: &str) -> Provided {
    let mut guard = shared.saved();
    let Some(saved) = guard.as_mut() else {
        let _ = shared.host.clear_folder_data(Some(path));
        let status = shared.text("No search yet: “Find duplicates” is in the command bar and the context menu.", &[]);
        return Provided::Items { paths: Vec::new(), status, selected: Vec::new() };
    };
    let groups: Vec<&crate::scan::Group> = saved.groups.iter().filter(|g| g.listed()).collect();
    let labels: Vec<String> = groups
        .iter()
        .enumerate()
        .map(|(k, g)| {
            let (k, n, size) = ((k + 1).to_string(), g.present().count().to_string(), shared.size(g.size));
            shared.text("Group {} · {} × {}", &[&k, &n, &size])
        })
        .collect();
    let cells: Vec<(&str, &str, &str)> = groups
        .iter()
        .zip(&labels)
        .flat_map(|(g, label)| g.present().map(move |f| (f.path.as_str(), COLUMN, label.as_str())))
        .collect();
    let paths: Vec<String> = cells.iter().map(|(p, _, _)| (*p).to_owned()).collect();
    let status = if groups.is_empty() {
        shared.count(saved.files, "No duplicates left among 1 file", "No duplicates left among {} files", &[])
    } else {
        let groups = shared.count(groups.len(), "1 group of duplicates", "{} groups of duplicates", &[]);
        let freed = shared.size(saved.wasted());
        shared.text("{} · {} can be freed · Edit → Select duplicates … picks the copies to delete", &[&groups, &freed])
    };
    let data = FolderData { folder: path, marks: &[], cells: &cells, status: "" };
    if let Err(e) = shared.host.set_folder_data(&data) {
        shared.host.warn(&format!("cannot hand over the duplicate groups: {e}"));
    }
    drop(guard);
    check_later(shared);
    Provided::Items { paths, status, selected: Vec::new() }
}

/// Looks at the files of the result on a thread of its own – a large result or a volume that does not answer
/// takes longer than a call of filemar may – without holding the result meanwhile. Only when that changed what
/// the folder lists is it listed again (which asks for this once more, and ends there). One look at a time.
pub fn check_later(shared: &Arc<Shared>) {
    if shared.checking.swap(true, Ordering::AcqRel) {
        return;
    }
    let s = shared.clone();
    let spawned = std::thread::Builder::new().name("dupes-check".into()).spawn(move || {
        let files = s.saved().as_ref().map(crate::saved::Saved::files).unwrap_or_default();
        let mut seen = HashMap::with_capacity(files.len());
        for (size, file) in files {
            if s.stop.load(Ordering::Relaxed) {
                break;
            }
            seen.insert(file.path.clone(), look(size, &file));
        }
        let stopped = s.stop.load(Ordering::Relaxed);
        let mut guard = s.saved();
        let changed = match guard.as_mut() {
            Some(saved) if !stopped => {
                let changed = saved.apply(&seen);
                if changed {
                    s.store(saved);
                }
                changed
            }
            _ => false,
        };
        drop(guard);
        s.checking.store(false, Ordering::Release);
        if changed {
            let _ = s.host.refresh(Some(&s.folder()));
        }
    });
    // The plugin joins it before it unloads (the host is gone after that).
    match spawned {
        Ok(thread) => {
            let finished = shared.checker().replace(thread);
            if let Some(finished) = finished {
                let _ = finished.join();
            }
        }
        Err(_) => shared.checking.store(false, Ordering::Release),
    }
}
