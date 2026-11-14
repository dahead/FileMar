//! The descriptions of levels of virtual file systems as their plugins last answered them (`PROVIDE_LEVEL`,
//! `level_changed`): tabs, the window title, the breadcrumbs, the address bar and the status bar read them; a level
//! never described is named by its segment and uses its folder's profile.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

/// Levels remembered at most; all are forgotten when there are more (they are described again when visited).
const MAX: usize = 4096;

/// What a plugin said about a level (the entries to select are the visiting list's matter).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Described {
    pub title: String,
    pub address: String,
    pub status: String,
    /// Id of the level's profile; empty: the folder's.
    pub profile: String,
}

static LEVELS: Mutex<Option<HashMap<String, Described>>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut HashMap<String, Described>) -> R) -> R {
    f(LEVELS.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(HashMap::new))
}

/// Records what the plugin answered for the level `path`.
pub fn set(path: &str, described: Described) {
    with(|levels| {
        if levels.len() >= MAX && !levels.contains_key(path) {
            levels.clear();
        }
        match levels.get_mut(path) {
            Some(known) if *known == described => {}
            Some(known) => *known = described,
            None => {
                levels.insert(path.to_owned(), described);
            }
        }
    });
}

/// What the plugin last answered for `path`.
pub fn get(path: &str) -> Option<Described> {
    with(|levels| levels.get(path).cloned())
}

/// The title the plugin gave `path`, if any.
pub fn title(path: &str) -> Option<String> {
    with(|levels| levels.get(path).map(|l| l.title.clone()).filter(|t| !t.is_empty()))
}

/// Forgets every level of `plugin` (it stopped: its next run describes them again).
pub fn forget(plugin: &str) {
    let prefix = filemar_core::chain::path::<&str>(plugin, "", &[]);
    with(|levels| levels.retain(|path, _| !path.starts_with(&prefix)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_description_is_kept_until_its_plugin_is_forgotten() {
        let path = filemar_core::chain::path("levels-test", "f", &["a"]);
        assert_eq!(get(&path), None);
        set(&path, Described { title: "A".into(), profile: "table".into(), ..Described::default() });
        assert_eq!((title(&path), get(&path).map(|d| d.profile)), (Some("A".into()), Some("table".into())));
        set(&path, Described::default());
        assert_eq!(title(&path), None);
        forget("levels-test");
        assert_eq!(get(&path), None);
    }
}
