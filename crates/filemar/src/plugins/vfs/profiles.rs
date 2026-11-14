//! The profiles plugins registered for the levels of their virtual file systems (API 0.9): what a level offers –
//! its columns and the sort, grouping and view of its first show. Everything that asks "what is offered in this
//! level" reads the level's profile here ([`of_level`]): the one its description names, else its folder's.

use filemar_core::virtual_folder;
use filemar_plugin_host::client::Profile;
use std::path::Path;
use std::sync::{Arc, PoisonError, RwLock};

struct Entry {
    plugin: String,
    profile: Arc<Profile>,
}

static TABLE: RwLock<Vec<Entry>> = RwLock::new(Vec::new());

fn write(f: impl FnOnce(&mut Vec<Entry>)) {
    f(&mut TABLE.write().unwrap_or_else(PoisonError::into_inner));
}

/// Registers `plugin`'s profile, replacing its profile of the same id.
pub fn set(plugin: &str, profile: Profile) {
    write(|t| {
        let profile = Arc::new(profile);
        match t.iter_mut().find(|e| e.plugin == plugin && e.profile.id == profile.id) {
            Some(e) => e.profile = profile,
            None => t.push(Entry { plugin: plugin.to_owned(), profile }),
        }
    });
}

/// Removes `plugin`'s profiles with these ids (all of them: `None`).
pub fn remove(plugin: &str, ids: Option<&[String]>) {
    write(|t| t.retain(|e| !(e.plugin == plugin && ids.is_none_or(|ids| ids.contains(&e.profile.id)))));
}

pub fn clear() {
    write(Vec::clear);
}

/// `plugin`'s profile `id`.
pub fn get(plugin: &str, id: &str) -> Option<Arc<Profile>> {
    let table = TABLE.read().unwrap_or_else(PoisonError::into_inner);
    table.iter().find(|e| e.plugin == plugin && e.profile.id == id).map(|e| e.profile.clone())
}

/// The profile of the level `path`: the one its description names (`named`; empty or not registered: none), else
/// its folder's. `None` when `path` is no level or its plugin does not run.
pub fn of_level_named(path: &Path, named: &str) -> Option<Arc<Profile>> {
    let level = virtual_folder::vfs_level(path)?;
    let own = (!named.is_empty()).then(|| get(level.plugin, named)).flatten();
    own.or_else(|| get(level.plugin, &super::super::virtual_folders::profile_id(path)?))
}

/// The profile of the level `path` as its plugin last described it.
pub fn of_level(path: &Path) -> Option<Arc<Profile>> {
    let named = path.to_str().and_then(super::levels::get).map(|d| d.profile).unwrap_or_default();
    of_level_named(path, &named)
}

#[cfg(test)]
mod tests {
    use super::*;
    use filemar_plugin_host::client::VirtualFolder;

    #[test]
    fn a_level_uses_the_profile_it_names_else_its_folders() {
        let profile =
            |id: &str, column: &str| Profile { id: id.into(), columns: vec![column.into()], ..Profile::default() };
        set("profiles-test", profile("plain", "name"));
        set("profiles-test", profile("table", "size"));
        let folder = VirtualFolder {
            id: "f".into(),
            scheme: "profiles-test".into(),
            separator: "/".into(),
            profile: "plain".into(),
            ..VirtualFolder::default()
        };
        super::super::super::virtual_folders::add("profiles-test", folder).unwrap();
        let path = filemar_core::chain::path("profiles-test", "f", &["a"]);
        let columns = |named: &str| of_level_named(Path::new(&path), named).map(|p| p.columns.clone());
        assert_eq!(columns(""), Some(vec!["name".to_owned()]));
        assert_eq!(columns("table"), Some(vec!["size".to_owned()]));
        assert_eq!(columns("unknown"), Some(vec!["name".to_owned()]));
        // Registering an id again replaces the profile.
        set("profiles-test", profile("table", "type"));
        assert_eq!(columns("table"), Some(vec!["type".to_owned()]));
        super::super::levels::set(
            &path,
            super::super::levels::Described { profile: "table".into(), ..Default::default() },
        );
        assert_eq!(of_level(Path::new(&path)).map(|p| p.columns.clone()), Some(vec!["type".to_owned()]));
        remove("profiles-test", Some(&["table".to_owned()]));
        assert_eq!(columns("table"), Some(vec!["name".to_owned()]));
        remove("profiles-test", None);
        assert_eq!(columns(""), None);
        super::super::super::virtual_folders::remove("profiles-test", None);
        super::super::levels::forget("profiles-test");
    }
}
