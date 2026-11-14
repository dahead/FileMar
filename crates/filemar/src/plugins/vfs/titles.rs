//! The names of levels of virtual file systems as their plugins last answered them (`title`, `address`): tabs, the
//! window title and the breadcrumbs of deeper levels read them; a level never answered is named by its segment.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

/// Levels remembered at most; all are forgotten when there are more (they are answered again when shown).
const MAX: usize = 4096;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Names {
    pub title: String,
    pub address: String,
}

static NAMES: Mutex<Option<HashMap<String, Names>>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut HashMap<String, Names>) -> R) -> R {
    f(NAMES.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(HashMap::new))
}

/// Records what the plugin answered for the level `path`.
pub fn set(path: &str, title: &str, address: &str) {
    with(|names| {
        if names.len() >= MAX && !names.contains_key(path) {
            names.clear();
        }
        let names = names.entry(path.to_owned()).or_default();
        if names.title != title || names.address != address {
            *names = Names { title: title.to_owned(), address: address.to_owned() };
        }
    });
}

/// What the plugin last answered for `path`.
pub fn get(path: &str) -> Option<Names> {
    with(|names| names.get(path).cloned())
}
