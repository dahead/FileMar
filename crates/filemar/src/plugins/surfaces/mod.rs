//! The surfaces plugins registered (API 0.9, `abi::surface`): what they show themselves as a view of the list
//! area, a page of the preview pane or a pane of the navigation pane. Which surfaces go with a list is [`for_list`]:
//! around real folders those for folders, in a level of a plugin's root those its profile names. The values of the
//! widget surfaces' controls are [`widgets`], the children of the node surfaces [`nodes`], what the canvases show
//! [`canvas`]; where windows show
//! surfaces, for the plugins' events, is [`shown`]. The windows draw them (`crate::surface`, `app/surfaces.rs`).

pub mod canvas;
pub mod nodes;
pub mod shown;
pub mod widgets;

use filemar_core::virtual_folder;
use filemar_plugin_api::abi::{SURFACE_FOLDERS, SURFACE_ROOTS};
use filemar_plugin_host::client::{Surface, SurfaceContent};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

/// Names a surface: its plugin and its id.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub plugin: String,
    pub id: String,
}

/// A registered surface.
#[derive(Debug)]
pub struct Def {
    pub key: Key,
    pub surface: Surface,
}

static TABLE: RwLock<Vec<Arc<Def>>> = RwLock::new(Vec::new());
/// How many surfaces are registered, read without the lock (a window without any skips its surface work).
static COUNT: AtomicUsize = AtomicUsize::new(0);

fn write(f: impl FnOnce(&mut Vec<Arc<Def>>)) {
    let mut table = TABLE.write().unwrap_or_else(PoisonError::into_inner);
    f(&mut table);
    COUNT.store(table.len(), Ordering::Relaxed);
}

/// Whether any plugin registered a surface.
pub fn any() -> bool {
    COUNT.load(Ordering::Relaxed) > 0
}

/// Registers `plugin`'s surface, replacing its surface of the same id: its controls start with the values it
/// names, its nodes are read anew.
pub fn set(plugin: &str, surface: Surface) {
    let key = Key { plugin: plugin.to_owned(), id: surface.id.clone() };
    if let SurfaceContent::Widgets(controls) = &surface.content {
        widgets::reset(&key, controls);
    }
    nodes::forget(&key);
    canvas::forget(&key);
    let def = Arc::new(Def { key, surface });
    write(|t| match t.iter_mut().find(|d| d.key == def.key) {
        Some(known) => *known = def,
        None => t.push(def),
    });
}

/// Removes `plugin`'s surfaces with these ids (all of them: `None`).
pub fn remove(plugin: &str, ids: Option<&[String]>) {
    let gone = |d: &Def| d.key.plugin == plugin && ids.is_none_or(|ids| ids.contains(&d.key.id));
    let mut removed = Vec::new();
    write(|t| {
        removed = t.iter().filter(|d| gone(d)).map(|d| d.key.clone()).collect();
        t.retain(|d| !gone(d));
    });
    for key in removed {
        widgets::forget(&key);
        nodes::forget(&key);
        canvas::forget(&key);
    }
}

pub fn clear() {
    let mut all = Vec::new();
    write(|t| all = std::mem::take(t));
    for def in all {
        widgets::forget(&def.key);
        nodes::forget(&def.key);
        canvas::forget(&def.key);
    }
}

/// The surface `key` as it is registered now.
pub fn get(key: &Key) -> Option<Arc<Def>> {
    TABLE.read().unwrap_or_else(PoisonError::into_inner).iter().find(|d| d.key == *key).cloned()
}

/// The surfaces of `place` (`SURFACE_*`) that go with a list showing `folder`: in a level of a plugin's root
/// those its profile names (for the plugin's roots), in the profile's order; around anything else those for
/// folders, in the order they were registered.
pub fn for_list(place: u32, folder: &Path) -> Vec<Arc<Def>> {
    let table = TABLE.read().unwrap_or_else(PoisonError::into_inner);
    let of_place = |d: &&Arc<Def>| d.surface.place == place;
    match virtual_folder::vfs_level(folder) {
        Some(level) => {
            let Some(profile) = super::vfs::profiles::of_level(folder) else { return Vec::new() };
            profile
                .offers
                .surfaces
                .iter()
                .filter_map(|id| table.iter().find(|d| d.key.plugin == level.plugin && d.key.id == *id))
                .filter(of_place)
                .filter(|d| d.surface.targets & SURFACE_ROOTS != 0)
                .cloned()
                .collect()
        }
        None => table.iter().filter(of_place).filter(|d| d.surface.targets & SURFACE_FOLDERS != 0).cloned().collect(),
    }
}

/// Whether a level of a plugin's root offers one of filemar's built-in views: outside such a level always; in one,
/// where its profile names a view command (`"View(Details)"`, …).
pub fn builtin_views(folder: &Path) -> bool {
    if virtual_folder::vfs_level(folder).is_none() {
        return true;
    }
    super::vfs::profiles::of_level(folder).is_none_or(|p| p.offers.commands.iter().any(|c| c.starts_with("View(")))
}

#[cfg(test)]
mod tests;
