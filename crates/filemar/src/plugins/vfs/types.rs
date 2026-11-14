//! The node types plugins registered (API 0.9): what a node is – its name, its icon, whether it is a container –
//! and what filemar may ask of it; and the kinds of the fields they registered. Read from workers and the UI thread
//! alike.

use filemar_plugin_host::client::NodeType;
use std::sync::{Arc, PoisonError, RwLock};

struct Entry {
    plugin: String,
    node_type: Arc<NodeType>,
}

static TABLE: RwLock<Vec<Entry>> = RwLock::new(Vec::new());

/// The kinds (`FIELD_TEXT` … `FIELD_CREATED`) and titles of the plugins' fields: (plugin, field id, kind, title).
static FIELDS: RwLock<Vec<(String, String, u32, String)>> = RwLock::new(Vec::new());

fn write_fields(f: impl FnOnce(&mut Vec<(String, String, u32, String)>)) {
    f(&mut FIELDS.write().unwrap_or_else(PoisonError::into_inner));
}

fn write(f: impl FnOnce(&mut Vec<Entry>)) {
    f(&mut TABLE.write().unwrap_or_else(PoisonError::into_inner));
}

/// Registers `plugin`'s node type, replacing its type of the same id.
pub fn set(plugin: &str, node_type: NodeType) {
    write(|t| {
        let node_type = Arc::new(node_type);
        match t.iter_mut().find(|e| e.plugin == plugin && e.node_type.id == node_type.id) {
            Some(e) => e.node_type = node_type,
            None => t.push(Entry { plugin: plugin.to_owned(), node_type }),
        }
    });
}

/// Records the kind and the title of `plugin`'s field `id`.
pub fn set_field(plugin: &str, id: &str, kind: u32, title: &str) {
    write_fields(|t| match t.iter_mut().find(|(p, f, ..)| p == plugin && f == id) {
        Some(known) => (known.2, known.3) = (kind, title.to_owned()),
        None => t.push((plugin.to_owned(), id.to_owned(), kind, title.to_owned())),
    });
}

/// The kind of `plugin`'s field `id`.
pub fn field_kind(plugin: &str, id: &str) -> Option<u32> {
    field(plugin, id).map(|(kind, _)| kind)
}

/// The kind and the title of `plugin`'s field `id`.
pub fn field(plugin: &str, id: &str) -> Option<(u32, String)> {
    let table = FIELDS.read().unwrap_or_else(PoisonError::into_inner);
    table.iter().find(|(p, f, ..)| p == plugin && f == id).map(|known| (known.2, known.3.clone()))
}

/// Removes `plugin`'s node types and fields with these ids (all of them: `None`).
pub fn remove(plugin: &str, ids: Option<&[String]>) {
    write(|t| t.retain(|e| !(e.plugin == plugin && ids.is_none_or(|ids| ids.contains(&e.node_type.id)))));
    write_fields(|t| t.retain(|(p, f, ..)| !(p == plugin && ids.is_none_or(|ids| ids.contains(f)))));
}

pub fn clear() {
    write(Vec::clear);
    write_fields(Vec::clear);
}

/// `plugin`'s node type `id`.
pub fn get(plugin: &str, id: &str) -> Option<Arc<NodeType>> {
    let table = TABLE.read().unwrap_or_else(PoisonError::into_inner);
    table.iter().find(|e| e.plugin == plugin && e.node_type.id == id).map(|e| e.node_type.clone())
}

/// The `CAN_*` flags of `plugin`'s node type `id`; 0 for a type it has not registered.
pub fn capabilities(plugin: &str, id: &str) -> u32 {
    get(plugin, id).map_or(0, |t| t.capabilities)
}

/// The node types the user can create in a container of `plugin`'s type `id`: (type id, label), in the order the
/// type lists them; a listed type that is not registered is left out.
pub fn creatable(plugin: &str, id: &str) -> Vec<(String, String)> {
    let Some(container) = get(plugin, id) else { return Vec::new() };
    let labeled = |id: &String| get(plugin, id).map(|t| (id.clone(), t.label.clone()));
    container.creates.iter().filter_map(labeled).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use filemar_plugin_api::abi::{CAN_READ, CAN_SEEK};

    #[test]
    fn a_type_registered_again_replaces_the_first_and_goes_with_its_plugin() {
        let node_type =
            |capabilities| NodeType { id: "blob".into(), label: "Blob".into(), capabilities, ..NodeType::default() };
        set("types-test", node_type(CAN_READ));
        assert_eq!(capabilities("types-test", "blob"), CAN_READ);
        set("types-test", node_type(CAN_READ | CAN_SEEK));
        assert_eq!((capabilities("types-test", "blob"), capabilities("types-test", "none")), (CAN_READ | CAN_SEEK, 0));
        assert_eq!(capabilities("another-plugin", "blob"), 0);
        set_field("types-test", "size", 1, "Bytes");
        set_field("types-test", "size", 2, "Size");
        assert_eq!((field("types-test", "size"), field_kind("types-test", "none")), (Some((2, "Size".into())), None));
        remove("types-test", Some(&["blob".to_owned(), "size".to_owned()]));
        assert!(get("types-test", "blob").is_none() && field_kind("types-test", "size").is_none());
    }
}
