//! The node types of the containers lists show: what can be done in a container – search it, create nodes in it,
//! delete into its trash – is a matter of its type. A root's type is registered with it; a container entered from
//! a list has the type that list showed for it; any other one (a typed address, a restored tab) is asked from its
//! plugin once (`stat`).

use filemar_core::virtual_folder;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

/// Containers remembered at most; all are forgotten when there are more (they are learned again when visited).
const MAX: usize = 4096;

/// The id of the node type by the container's path; empty: its plugin did not say.
static KINDS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut HashMap<String, String>) -> R) -> R {
    f(KINDS.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(HashMap::new))
}

/// The node `path` is of the type `node_type` (a list shows it so).
pub fn note(path: &str, node_type: &str) {
    with(|kinds| {
        if kinds.len() >= MAX && !kinds.contains_key(path) {
            kinds.clear();
        }
        match kinds.get_mut(path) {
            Some(known) if known == node_type => {}
            Some(known) => node_type.clone_into(known),
            None => {
                kinds.insert(path.to_owned(), node_type.to_owned());
            }
        }
    });
}

/// The id of the node type of the container `path`; empty when its plugin does not say. Asks the plugin for a
/// container never seen in a list and blocks until it answered: call it from a worker (`stop` ends the wait).
pub fn of(path: &Path, stop: &dyn Fn() -> bool) -> String {
    let (Some(level), Some(key)) = (virtual_folder::vfs_level(path), path.to_str()) else { return String::new() };
    if level.argument.is_empty() {
        return super::super::virtual_folders::root_type(path).unwrap_or_default();
    }
    if let Some(known) = with(|kinds| kinds.get(key).cloned()) {
        return known;
    }
    let asked = super::stream::node(path, stop).map(|(stat, _)| stat.node_type().to_owned());
    if stop() {
        return String::new();
    }
    let node_type = asked.unwrap_or_default();
    note(key, &node_type);
    node_type
}

/// The id of the node type of the container `path` when it is known without asking its plugin (a root, or a
/// container a list showed); `None` otherwise.
pub fn known(path: &Path) -> Option<String> {
    let level = virtual_folder::vfs_level(path)?;
    if level.argument.is_empty() {
        return super::super::virtual_folders::root_type(path);
    }
    with(|kinds| kinds.get(path.to_str()?).cloned()).filter(|t| !t.is_empty())
}

/// Forgets every container of `plugin` (it stopped: its next run may register other types).
pub fn forget(plugin: &str) {
    let prefix = filemar_core::chain::path::<&str>(plugin, "", &[]);
    with(|kinds| kinds.retain(|path, _| !path.starts_with(&prefix)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_container_seen_in_a_list_keeps_its_type_until_its_plugin_is_forgotten() {
        let path = filemar_core::chain::path("kinds-test", "db", &["users"]);
        note(&path, "table");
        note(&path, "view");
        assert_eq!(of(Path::new(&path), &|| false), "view");
        forget("kinds-test");
        assert_eq!(with(|kinds| kinds.get(&path).cloned()), None);
        assert_eq!(of(Path::new("/no/node"), &|| false), "");
    }
}
