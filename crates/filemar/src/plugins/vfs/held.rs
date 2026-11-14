//! The levels of virtual file systems that lists show or cache. A list holds the level it shows and each one in its
//! cache through a [`Hold`]; when the last hold of a level is dropped (the list moves on, the cache or the memory
//! budget drops it, the list closes) its plugin hears `EVENT_FOLDER_RELEASED`. The plugin can ask for every level
//! it holds (`get_held_folders`).

use filemar_core::virtual_folder;
use filemar_plugin_host::client::Event;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

/// Level path → number of holds.
static HELD: Mutex<Option<HashMap<String, u32>>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut HashMap<String, u32>) -> R) -> R {
    f(HELD.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(HashMap::new))
}

/// A list's hold on a level; dropping it releases the level.
#[derive(Debug)]
pub struct Hold(String);

impl Hold {
    /// Holds `path` if it is a level of a virtual file system.
    pub fn new(path: &Path) -> Option<Hold> {
        virtual_folder::vfs_level(path)?;
        let path = path.to_str()?.to_owned();
        with(|held| *held.entry(path.clone()).or_default() += 1);
        Some(Hold(path))
    }
}

impl Clone for Hold {
    fn clone(&self) -> Hold {
        with(|held| *held.entry(self.0.clone()).or_default() += 1);
        Hold(self.0.clone())
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        let released = with(|held| {
            let count = held.get_mut(&self.0)?;
            *count -= 1;
            (*count == 0).then(|| held.remove(&self.0))
        });
        if released.is_none() {
            return;
        }
        let Some(plugin) = virtual_folder::plugin_folder(Path::new(&self.0)).map(|p| p.plugin.to_owned()) else {
            return;
        };
        if let Some(client) = super::super::providers::client() {
            client.notify(&plugin, Event::FolderReleased { path: std::mem::take(&mut self.0) });
        }
    }
}

/// Every level of `plugin` that a list holds.
pub fn held(plugin: &str) -> Vec<String> {
    with(|held| {
        held.keys()
            .filter(|p| virtual_folder::plugin_folder(Path::new(p.as_str())).is_some_and(|f| f.plugin == plugin))
            .cloned()
            .collect()
    })
}

/// Whether a list holds `path`.
#[cfg(test)]
pub fn is_held(path: &str) -> bool {
    with(|held| held.contains_key(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_is_held_until_its_last_hold_is_dropped() {
        let path = filemar_core::chain::path("held-test", "f", &["a"]);
        let first = Hold::new(Path::new(&path)).unwrap();
        let second = first.clone();
        assert_eq!(held("held-test"), std::slice::from_ref(&path));
        drop(first);
        assert!(is_held(&path));
        drop(second);
        assert!(held("held-test").is_empty());
        assert!(Hold::new(Path::new("/tmp")).is_none());
    }
}
