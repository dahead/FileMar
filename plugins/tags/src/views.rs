//! The virtual folders: every item with one tag (`::Plugin:tags/tag/<name>`) and every tagged item
//! (`::Plugin:tags/all`), listed from the index, with the items' marks as the folder's data, named by their paths.
//! Listing touches no file – it runs on the plugin's thread, inside a call filemar waits for. The attributes stay
//! the truth all the same: the worker looks at the listed items afterwards ([`verify`]), and when one lost the tag
//! or is gone the index follows and the folder is listed again.

use crate::shared::{ALL_FOLDER, Shared, TAG_FOLDER};
use crate::store::look;
use crate::worker::{Job, Worker};
use filemar_plugin_api::{FolderData, Provided};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// The items of virtual folder `folder` (its id) with `argument`; `path` is its whole path.
pub fn list(shared: &Shared, worker: &Worker, folder: &str, argument: &str, path: &str) -> Provided {
    let tag = match folder {
        TAG_FOLDER => Some(argument),
        ALL_FOLDER => None,
        _ => return Provided::Items { paths: Vec::new(), status: String::new(), selected: Vec::new() },
    };
    let mut marks: Vec<(String, String)> = Vec::new();
    let paths = {
        let store = shared.store();
        let paths = store.items(tag);
        for p in &paths {
            for name in store.index.get(p).into_iter().flatten() {
                if let Some(t) = store.tag(name) {
                    marks.push((p.clone(), t.mark_id()));
                }
            }
        }
        paths
    };
    let pairs: Vec<(&str, &str)> = marks.iter().map(|(n, m)| (n.as_str(), m.as_str())).collect();
    let _ = shared.host.set_folder_data(&FolderData { folder: path, marks: &pairs, status: "", cells: &[] });
    // Items of a volume that is away are in the index and not in the list: filemar leaves missing paths out.
    let n = paths.len();
    let status = match tag {
        Some(t) => shared.count(n, "1 item tagged “{}”", "{} items tagged “{}”", &[t]),
        None => shared.count(n, "1 tagged item", "{} tagged items", &[]),
    };
    worker.send(Job::Verify(tag.map(str::to_owned)));
    Provided::Items { paths, status, selected: Vec::new() }
}

/// Looks at the indexed items with `tag` (`None`: all) – on the worker. What the files say goes into the index;
/// only when that changed it are the virtual folders listed again (which asks for this once more, and ends
/// there: nothing changes the second time).
pub fn verify(shared: &Shared, tag: Option<&str>, stop: &AtomicBool) {
    // Read without holding the store: the plugin's thread needs it meanwhile.
    let candidates = shared.store().items(tag);
    let mut seen = Vec::with_capacity(candidates.len());
    for path in candidates {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let found = look(Path::new(&path));
        seen.push((path, found));
    }
    let mut store = shared.store();
    if store.learn(seen) {
        let _ = store.save_index();
        shared.publish_sidebar(&store);
        drop(store);
        shared.refresh_views();
    }
}
