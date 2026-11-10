//! The virtual folders: every item with one tag (`::Plugin:tags/tag/<name>`) and every tagged item
//! (`::Plugin:tags/all`), listed from the index. The attributes stay the truth: each listed item is read again
//! (an item that lost the tag or is gone drops out of the index), and the items' marks go along as the folder's
//! data, named by their paths.

use crate::attrs;
use crate::shared::{ALL_FOLDER, Shared, TAG_FOLDER};
use filemar_plugin_api::{FolderData, Provided};
use std::path::Path;

/// The items of virtual folder `folder` (its id) with `argument`; `path` is its whole path.
pub fn list(shared: &Shared, folder: &str, argument: &str, path: &str) -> Provided {
    let tag = match folder {
        TAG_FOLDER => Some(argument),
        ALL_FOLDER => None,
        _ => return Provided::Items { paths: Vec::new(), status: String::new(), selected: Vec::new() },
    };
    let candidates = shared.store().items(tag);
    // Read without holding the store: the worker may need it meanwhile.
    let read: Vec<(String, Option<Vec<String>>)> = candidates
        .into_iter()
        .map(|p| {
            let tags = if Path::new(&p).exists() { attrs::read(Path::new(&p)).ok() } else { Some(Vec::new()) };
            (p, tags)
        })
        .collect();
    let mut paths: Vec<String> = Vec::with_capacity(read.len());
    let mut marks: Vec<(String, String)> = Vec::new();
    {
        let mut store = shared.store();
        let mut changed = false;
        for (p, tags) in read {
            // An item whose attributes cannot be read keeps what the index knows.
            let tags = match tags {
                Some(tags) => {
                    changed |= store.set_item(&p, tags.clone());
                    tags
                }
                None => store.index.get(&p).cloned().unwrap_or_default(),
            };
            if tags.is_empty() || tag.is_some_and(|t| !tags.iter().any(|x| x == t)) {
                continue;
            }
            for name in &tags {
                if let Some(t) = store.tag(name) {
                    marks.push((p.clone(), t.mark_id()));
                }
            }
            paths.push(p);
        }
        if changed {
            let _ = store.save_index();
            shared.publish_sidebar(&store);
        }
    }
    let pairs: Vec<(&str, &str)> = marks.iter().map(|(n, m)| (n.as_str(), m.as_str())).collect();
    let _ = shared.host.set_folder_data(&FolderData { folder: path, marks: &pairs, status: "", cells: &[] });
    let n = paths.len();
    let status = match tag {
        Some(t) => shared.count(n, "1 item tagged “{}”", "{} items tagged “{}”", &[t]),
        None => shared.count(n, "1 tagged item", "{} tagged items", &[]),
    };
    Provided::Items { paths, status, selected: Vec::new() }
}
