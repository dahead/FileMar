//! The plugins' roots (`::Vfs:<plugin>/<root>/<chain>`): which exist, what they are called (tabs, address bar,
//! window title), their schemes, node types and default profiles; the sort, grouping and view of a level's first
//! show come from its profile ([`super::vfs::profiles`]). The table is process-wide like the providers', so workers
//! and title code read it without the UI.

use filemar_core::virtual_folder::{self, PluginFolder};
use filemar_plugin_host::client::{VIRTUAL_CACHE, VirtualFolder};
use std::path::Path;
use std::sync::{PoisonError, RwLock};

struct Entry {
    plugin: String,
    folder: VirtualFolder,
}

static TABLE: RwLock<Vec<Entry>> = RwLock::new(Vec::new());

fn read<R>(f: impl FnOnce(&[Entry]) -> R) -> R {
    f(&TABLE.read().unwrap_or_else(PoisonError::into_inner))
}

fn write(f: impl FnOnce(&mut Vec<Entry>)) {
    f(&mut TABLE.write().unwrap_or_else(PoisonError::into_inner));
}

/// Adds `plugin`'s root; a scheme that another root owns already (the first to register it keeps it) is refused with
/// that root's plugin.
pub fn add(plugin: &str, folder: VirtualFolder) -> Result<(), String> {
    let mut owner = None;
    write(|t| {
        let same = |e: &Entry| e.plugin == plugin && e.folder.id == folder.id;
        if !folder.scheme.is_empty()
            && let Some(e) = t.iter().find(|e| e.folder.scheme == folder.scheme && !same(e))
        {
            owner = Some(e.plugin.clone());
            return;
        }
        t.retain(|e| !same(e));
        t.push(Entry { plugin: plugin.to_owned(), folder });
    });
    owner.map_or(Ok(()), Err)
}

/// The plugin and root id owning `scheme` (lowercase, without `://`).
pub fn by_scheme(scheme: &str) -> Option<(String, String)> {
    read(|t| t.iter().find(|e| e.folder.scheme == scheme).map(|e| (e.plugin.clone(), e.folder.id.clone())))
}

/// Removes `plugin`'s roots with these ids (all of them: `None`).
pub fn remove(plugin: &str, ids: Option<&[String]>) {
    write(|t| t.retain(|e| !(e.plugin == plugin && ids.is_none_or(|ids| ids.contains(&e.folder.id)))));
}

/// What the path of a level names, while its plugin runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Info {
    pub plugin: String,
    /// The root's title (translated).
    pub title: String,
    /// The level's chain below the root; empty for the root itself.
    pub argument: String,
    /// Id of the plugin's icon; empty: none.
    pub icon: String,
    /// First show (from the level's profile): sort column as `list_set_sort` names it (empty: unchanged),
    /// `SORT_*`, the id of a field to group by (empty: unchanged) and `VIEW_*` (`VIEW_DEFAULT`: unchanged).
    pub sort: String,
    pub sort_order: u32,
    pub group_by: String,
    pub view: u32,
    /// The scheme of its addresses and what joins their segments.
    pub scheme: String,
    pub separator: String,
    /// Visited levels are kept and shown again without asking ([`VIRTUAL_CACHE`]).
    pub cache: bool,
}

fn find<'a>(t: &'a [Entry], parts: &PluginFolder<'_>) -> Option<&'a Entry> {
    t.iter().find(|e| e.plugin == parts.plugin && e.folder.id == parts.folder)
}

/// The root that the level `path` lies in, if its plugin registered it.
pub fn info(path: &Path) -> Option<Info> {
    let parts = virtual_folder::vfs_level(path)?;
    let mut info = read(|t| {
        let e = find(t, &parts)?;
        Some(Info {
            plugin: e.plugin.clone(),
            title: e.folder.title.clone(),
            argument: parts.argument.to_owned(),
            icon: e.folder.icon.clone(),
            sort: String::new(),
            sort_order: filemar_plugin_api::abi::SORT_ASCENDING,
            group_by: String::new(),
            view: filemar_plugin_api::abi::VIEW_DEFAULT,
            scheme: e.folder.scheme.clone(),
            separator: e.folder.separator.clone(),
            cache: e.folder.flags & VIRTUAL_CACHE != 0,
        })
    })?;
    // A level's sort, grouping and view of its first show come from its profile.
    if let Some(profile) = super::vfs::profiles::of_level(path) {
        // A profile names the label or a field; the list knows them as its name column and a plugin's column.
        info.sort = match profile.sort.as_str() {
            "" => String::new(),
            filemar_plugin_api::abi::SORT_BY_LABEL => "name".to_owned(),
            field => format!("{}{field}", filemar_plugin_api::abi::COLUMN_PLUGIN_PREFIX),
        };
        info.group_by.clone_from(&profile.group_by);
        (info.sort_order, info.view) = (profile.sort_order, profile.view);
    }
    Some(info)
}

/// The id of the profile that the root of `path` gives the levels that name none.
pub fn profile_id(path: &Path) -> Option<String> {
    let parts = virtual_folder::vfs_level(path)?;
    read(|t| find(t, &parts).map(|e| e.folder.profile.clone()))
}

/// The id of the node type of the root that `path` lies in.
pub fn root_type(path: &Path) -> Option<String> {
    let parts = virtual_folder::vfs_level(path)?;
    read(|t| find(t, &parts).map(|e| e.folder.node_type.clone()))
}

/// What tabs and the window title call the level `path`: the title its plugin gave it, else its last segment, else
/// the root's title (its id while its plugin does not run).
pub fn name(path: &Path) -> Option<String> {
    let parts = virtual_folder::vfs_level(path)?;
    let titled = super::vfs::levels::title(path.to_str()?);
    let last = || filemar_core::chain::last(parts.argument).map(std::borrow::Cow::into_owned);
    let top = || info(path).map_or_else(|| parts.folder.to_owned(), |i| i.title);
    Some(titled.or_else(last).unwrap_or_else(top))
}

/// The plugin's icon of the root of `path` (tab, address bar), if it has one.
pub fn icon(path: &Path, window: &gpui::Window, cx: &gpui::App) -> Option<crate::icons::Icon> {
    let info = info(path).filter(|i| !i.icon.is_empty())?;
    let shared = crate::shared::Shared::get(cx);
    let set = shared.plugins.view.icon(&info.plugin, &info.icon)?;
    let dark = crate::theme::palette(shared.settings.theme, window).dark;
    Some(set.at(crate::theme::metrics::ICON_SMALL, window.scale_factor(), dark))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_is_named_by_its_last_segment_and_the_root_by_its_title() {
        let root = VirtualFolder {
            id: "tag-view".into(),
            title: "Tag".into(),
            scheme: "tagtest".into(),
            ..Default::default()
        };
        add("tags-test", root).unwrap();
        let level = filemar_core::chain::path("tags-test", "tag-view", &["Work", "2026"]);
        assert_eq!(name(Path::new(&level)).as_deref(), Some("2026"));
        let top = filemar_core::chain::path::<&str>("tags-test", "tag-view", &[]);
        assert_eq!(
            (name(Path::new(&top)).as_deref(), info(Path::new(&top)).map(|i| i.title)),
            (Some("Tag"), Some("Tag".to_owned()))
        );
        remove("tags-test", None);
        assert!(info(Path::new(&top)).is_none());
    }

    #[test]
    fn the_first_plugin_keeps_a_scheme() {
        let sftp = |id: &str| VirtualFolder { id: id.into(), scheme: "sftp-test".into(), ..VirtualFolder::default() };
        add("first-owner", sftp("remote")).unwrap();
        assert_eq!(add("second-owner", sftp("remote")), Err("first-owner".to_owned()));
        assert_eq!(by_scheme("sftp-test"), Some(("first-owner".to_owned(), "remote".to_owned())));
        // Registering its own folder again is no conflict.
        add("first-owner", sftp("remote")).unwrap();
        remove("first-owner", None);
        add("second-owner", sftp("remote")).unwrap();
        remove("second-owner", None);
    }
}
