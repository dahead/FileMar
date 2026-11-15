//! What the plugin's thread and its worker share: the store, the folders shown lately, and how the tags appear in
//! filemar – a mark per tag (its name in the "Tags" column in its color, a dot over the item's icon), the root
//! `tags://` with "All tagged items" and a node per tag, and the navigation pane section "Tags" that shows them.

use crate::store::{Store, Tag};
use filemar_plugin_api::{Address, Color, Host, Icon, Mark, MenuEntry, MenuPlace, Node, NodeChanges, NodeType, Value};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The field whose column the tags' names go into.
pub const COLUMN: &str = "column";
/// The field of a node's number of items, and the one of an item's real path.
pub const COUNT: &str = "count";
pub const PATH: &str = "path";
/// The navigation pane section.
pub const SECTION: &str = "tag-list";
/// The root, its node type and the profile of its children (the tags); one id space with the plugin's other
/// contributions.
pub const ROOT: &str = "tag-root";
pub const ROOT_TYPE: &str = "tag-root-type";
pub const LIST_PROFILE: &str = "tag-nodes";
/// The node of every tagged item and its type (the ids of tag nodes are digits).
pub const ALL: &str = "all";
pub const ALL_TYPE: &str = "all-type";
/// The tagged items and the profile of their lists.
pub const ITEM_TYPE: &str = "item";
pub const ITEMS_PROFILE: &str = "items";
/// The icon of "All tagged items" and of the root.
pub const TAG_ICON: &str = "tag-icon";
/// The context menu entries of the tag nodes: (entry, command).
const NODE_ENTRIES: [(&str, &str); 4] = [
    ("new-entry", "new-tag"),
    ("rename-entry", "rename-tag"),
    ("recolor-entry", "recolor-tag"),
    ("delete-entry", "delete-tag"),
];
/// Folders remembered as shown lately.
const RECENT: usize = 64;

pub struct Shared {
    pub host: Host,
    store: Mutex<Store>,
    recent: Mutex<VecDeque<String>>,
    /// What each open dialog is for.
    pub dialogs: crate::dialogs::Open,
    /// The ids of the root's children filemar was given last, and the node types the tag menu entries are for.
    shown: Mutex<(Vec<String>, Vec<String>)>,
    /// The worker's job that shows its progress (0: none) and whether the user cancelled it.
    job: AtomicU64,
    cancelled: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    pub fn new(host: Host, store: Store) -> Shared {
        Shared {
            host,
            store: Mutex::new(store),
            recent: Mutex::default(),
            dialogs: Default::default(),
            shown: Mutex::default(),
            job: AtomicU64::new(0),
            cancelled: AtomicBool::new(false),
        }
    }

    pub fn store(&self) -> MutexGuard<'_, Store> {
        lock(&self.store)
    }

    /// `text` in filemar's language with `{}` replaced by `args` in turn.
    pub fn text(&self, text: &str, args: &[&str]) -> String {
        let mut out = self.host.translate(text);
        for arg in args {
            out = out.replacen("{}", arg, 1);
        }
        out
    }

    /// [`Self::text`] with `one` for a single item (its `{}` get `args`), else `many` (its first `{}` gets `n`, the
    /// others `args`).
    pub fn count(&self, n: usize, one: &str, many: &str, args: &[&str]) -> String {
        let n_text = n.to_string();
        let mut all = vec![n_text.as_str()];
        all.extend_from_slice(args);
        if n == 1 { self.text(one, args) } else { self.text(many, &all) }
    }

    /// Remembers a folder a list showed.
    pub fn remember(&self, folder: &str) {
        let mut recent = lock(&self.recent);
        recent.retain(|f| f != folder);
        if recent.len() == RECENT {
            recent.pop_front();
        }
        recent.push_back(folder.to_owned());
    }

    /// The folders shown lately, oldest first.
    pub fn recent(&self) -> Vec<String> {
        lock(&self.recent).iter().cloned().collect()
    }

    /// The worker shows its progress as the job `job`; 0: it ended.
    pub fn set_job(&self, job: u64) {
        self.cancelled.store(false, Ordering::Release);
        self.job.store(job, Ordering::Release);
    }

    /// The user cancelled the job `job`.
    pub fn cancel(&self, job: u64) {
        if job != 0 && self.job.load(Ordering::Acquire) == job {
            self.cancelled.store(true, Ordering::Release);
        }
    }

    /// The user cancelled the worker's job.
    pub fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    /// Registers the mark, the dot and the node type of `tag` (again: after a rename or a new color).
    pub fn register_tag(&self, tag: &Tag) {
        let (mark, icon, node_type) = (tag.mark_id(), tag.icon_id(), tag.type_id());
        self.unregister_tag(tag);
        let pixels = dot(16, tag.color);
        let registered = self
            .host
            .register_icon(&Icon { id: &icon, width: 16, height: 16, rgba: &pixels, ..Icon::default() })
            .and_then(|()| {
                self.host.register_mark(&Mark {
                    id: &mark,
                    column: COLUMN,
                    text: &tag.name,
                    label: &tag.name,
                    color: Color::rgb(tag.color),
                    overlay: &icon,
                    ..Mark::default()
                })
            })
            .and_then(|()| {
                let label = "Tag";
                self.host.register_node_type(&NodeType {
                    id: &node_type,
                    label,
                    icon: &icon,
                    container: true,
                    ..NodeType::default()
                })
            });
        if let Err(e) = registered {
            self.host.warn(&format!("cannot register the tag {}: {e}", tag.name));
        }
    }

    pub fn unregister_tag(&self, tag: &Tag) {
        let _ = self.host.unregister(&tag.type_id());
        let _ = self.host.unregister(&tag.mark_id());
        let _ = self.host.unregister(&tag.icon_id());
    }

    /// The path of the node `id` below the root.
    pub fn child_path(&self, id: &str) -> String {
        self.host.node_path(&Address::root(ROOT).child(id)).unwrap_or_default()
    }

    /// The tag whose node `path` is.
    pub fn tag_of_path(&self, path: &str) -> Option<String> {
        let address = self.host.node_address(path).filter(|a| a.root == ROOT)?;
        let [id] = address.chain.as_slice() else { return None };
        self.store().tags.iter().find(|t| t.node_id() == *id).map(|t| t.name.clone())
    }

    /// The root's children: every tagged item, then each tag with its number of known items.
    pub fn tag_nodes(&self, store: &Store) -> Vec<Node> {
        let counts = store.counts();
        let count = |n: usize| vec![Value::Number(i64::try_from(n).unwrap_or(i64::MAX))];
        let mut nodes = vec![Node {
            label: self.host.translate("All tagged items"),
            values: count(store.index.len()),
            ..Node::new(ALL_TYPE, ALL)
        }];
        for tag in &store.tags {
            let n = counts.get(tag.name.as_str()).copied().unwrap_or(0);
            nodes.push(Node { label: tag.name.clone(), values: count(n), ..Node::new(&tag.type_id(), tag.node_id()) });
        }
        nodes
    }

    /// Hands the root's children as they are now to filemar: the navigation pane section and lists showing the
    /// root follow. The tags' context menu entries follow the tags.
    pub fn publish_sidebar(&self, store: &Store) {
        let nodes = self.tag_nodes(store);
        let types: Vec<String> = nodes.iter().map(|n| n.node_type.clone()).collect();
        let mut shown = lock(&self.shown);
        let (before, menu_types) = &mut *shown;
        // Every node as changed: filemar adds those it does not hold yet.
        let gone: Vec<String> =
            before.iter().filter(|id| !nodes.iter().any(|n| n.id == **id)).map(|id| self.child_path(id)).collect();
        let removed: Vec<&str> = gone.iter().map(String::as_str).collect();
        let root = self.host.node_path(&Address::root(ROOT)).unwrap_or_default();
        let changes = NodeChanges { added: &[], changed: &nodes, removed: &removed };
        if let Err(e) = self.host.nodes_changed(&root, &changes) {
            self.host.warn(&format!("cannot show the tags in the navigation pane: {e}"));
        }
        *before = nodes.iter().map(|n| n.id.clone()).collect();
        if *menu_types != types {
            self.register_node_entries(&types);
            *menu_types = types;
        }
    }

    /// The context menu entries of "All tagged items" and the tags, for their node types.
    fn register_node_entries(&self, types: &[String]) {
        let types: Vec<&str> = types.iter().map(String::as_str).collect();
        for (id, command) in NODE_ENTRIES {
            let _ = self.host.unregister(id);
            let entry = MenuEntry { id, command, ..MenuEntry::default() };
            if let Err(e) = self.host.register_menu_entry(&entry, MenuPlace::Nodes(&types)) {
                self.host.warn(&format!("cannot register the menu entry {id}: {e}"));
            }
        }
    }

    /// Lists showing a tag's node (any tag) or the one of every tagged item read it again.
    pub fn refresh_views(&self) {
        let ids: Vec<String> = self.store().tags.iter().map(Tag::node_id).collect();
        for id in ids.iter().map(String::as_str).chain([ALL]) {
            let _ = self.host.refresh(Some(&self.child_path(id)));
        }
    }
}

/// A filled circle in `color` (`0xRRGGBB`), `size` × `size` pixels of straight RGBA.
pub fn dot(size: u32, color: u32) -> Vec<u8> {
    let [_, r, g, b] = color.to_be_bytes();
    let c = size as f32 / 2.0;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let d = ((x as f32 + 0.5 - c).powi(2) + (y as f32 + 0.5 - c).powi(2)).sqrt();
            let alpha = ((c - 0.5 - d + 0.5).clamp(0.0, 1.0) * 255.0) as u8;
            rgba.extend_from_slice(&[r, g, b, alpha]);
        }
    }
    rgba
}

/// A gray tag (a label with a hole, pointing left), `size` × `size` pixels of straight RGBA.
pub fn tag_icon(size: u32) -> Vec<u8> {
    let s = size as f32;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let (px, py) = ((x as f32 + 0.5) / s, (y as f32 + 0.5) / s);
            let dy = (py - 0.5).abs();
            // The body from 0.38 to 0.92, the point narrowing to 0.08.
            let half = if px >= 0.38 { 0.28 } else { 0.28 * (px - 0.08) / 0.30 };
            let hole = ((px - 0.34).powi(2) + (py - 0.5).powi(2)).sqrt() < 0.07;
            let inside = (0.08..=0.92).contains(&px) && dy <= half && !hole;
            rgba.extend_from_slice(&[0x8B, 0x8D, 0x98, if inside { 255 } else { 0 }]);
        }
    }
    rgba
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_have_one_pixel_each() {
        assert_eq!(dot(16, 0xFF0000).len(), 16 * 16 * 4);
        assert_eq!(tag_icon(32).len(), 32 * 32 * 4);
    }

    #[test]
    fn a_dot_is_opaque_in_the_middle_and_clear_in_the_corner() {
        let pixels = dot(16, 0x00FF00);
        let at = |x: usize, y: usize| pixels[(y * 16 + x) * 4 + 3];
        assert_eq!((at(8, 8), at(0, 0)), (255, 0));
    }
}
