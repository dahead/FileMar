//! The root `tags://`: its children are "All tagged items" and a node per tag (the navigation pane section shows
//! them too), whose children are the tagged items – nodes that stand for the real files and folders (their value
//! of the field [`crate::shared::PATH`]), listed from the index with their tags as the value of the "Tags" field. Listing touches
//! no file – it runs on the plugin's thread. The attributes stay the truth all the same: the worker looks at the
//! listed items afterwards ([`verify`]), and when one lost the tag or is gone the index follows and the lists are
//! read again.

use crate::shared::{ALL, ITEM_TYPE, ITEMS_PROFILE, ROOT, Shared};
use crate::store::look;
use crate::worker::{Job, Worker};
use filemar_plugin_api::{Address, Description, Node, Value};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// Which list a node of the root shows.
enum Shown {
    /// The root: "All tagged items" and the tags.
    Tags,
    /// The items with this tag (`None`: every tagged item).
    Items(Option<String>),
}

/// What the node `address` lists; `None` for a node that is not (or no longer) there.
fn shown(shared: &Shared, address: &Address) -> Option<Shown> {
    if address.root != ROOT {
        return None;
    }
    match address.chain.as_slice() {
        [] => Some(Shown::Tags),
        [id] if id == ALL => Some(Shown::Items(None)),
        [id] => shared.store().tags.iter().find(|t| t.node_id() == *id).map(|t| Shown::Items(Some(t.name.clone()))),
        _ => None,
    }
}

/// The children of the node `address`.
pub fn children(shared: &Shared, worker: &Worker, address: &Address) -> Vec<Node> {
    let tag = match shown(shared, address) {
        Some(Shown::Tags) => return shared.tag_nodes(&shared.store()),
        Some(Shown::Items(tag)) => tag,
        None => return Vec::new(),
    };
    let mut marks: Vec<(String, String)> = Vec::new();
    let nodes = {
        let store = shared.store();
        let paths = store.items(tag.as_deref());
        let mut nodes = Vec::with_capacity(paths.len());
        for path in paths {
            let names = store.index.get(&path).map(Vec::as_slice).unwrap_or_default();
            marks.extend(names.iter().filter_map(|n| Some((path.clone(), store.tag(n)?.mark_id()))));
            let tags = names.join(", ");
            let name = Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned());
            nodes.push(Node {
                label: name.unwrap_or_else(|| path.clone()),
                values: vec![Value::Text(tags), Value::Text(path.clone())],
                ..Node::new(ITEM_TYPE, path)
            });
        }
        nodes
    };
    // The dots of their tags over their icons, as in a folder.
    if let Ok(container) = shared.host.node_path(address) {
        let pairs: Vec<(&str, &str)> = marks.iter().map(|(p, m)| (p.as_str(), m.as_str())).collect();
        let _ = shared.host.set_item_marks(&container, &pairs);
    }
    // The worker looks at them now.
    worker.send(Job::Verify(tag));
    nodes
}

/// What the node `address` says about itself: its title, the status bar text and the profile of its items.
pub fn describe(shared: &Shared, address: &Address) -> Description {
    let Some(Shown::Items(tag)) = shown(shared, address) else { return Description::default() };
    let n = shared.store().items(tag.as_deref()).len();
    let (title, status) = match &tag {
        Some(t) => (t.clone(), shared.count(n, "1 item tagged “{}”", "{} items tagged “{}”", &[t])),
        None => (shared.host.translate("All tagged items"), shared.count(n, "1 tagged item", "{} tagged items", &[])),
    };
    Description { title, status, profile: ITEMS_PROFILE.to_owned(), ..Description::default() }
}

/// Looks at the indexed items with `tag` (`None`: all) – on the worker. What the files say goes into the index;
/// only when that changed it are the lists read again (which asks for this once more, and ends there: nothing
/// changes the second time).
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
