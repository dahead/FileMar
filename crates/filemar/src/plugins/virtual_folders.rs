//! The plugins' virtual folders (API 0.4, `::Plugin:<plugin>/<folder>[/<argument>]`): which exist, what they are
//! called (tabs, address bar, window title) and listing them – the list's loader asks the plugin for the items'
//! paths on its worker thread (`PROVIDER_FOLDER`), never on the UI thread. The table is process-wide like the
//! providers', so workers and title code read it without the UI. Since API 0.5 a folder can be editable
//! (`VIRTUAL_EDITABLE`), preselect items and name a sort, grouping and view for its first show. A virtual file
//! system (API 0.9, a folder with a scheme) leaves all that to the profiles of its levels
//! ([`super::vfs::profiles`]).

use filemar_core::virtual_folder::{self, PluginFolder};
use filemar_plugin_api::abi::{PROVIDER_FOLDER, VIRTUAL_EDITABLE, VIRTUAL_FOLDER_COLUMN};
use filemar_plugin_host::client::VIRTUAL_CACHE;
use filemar_plugin_host::client::{ProvideRequest, Provided, VirtualFolder};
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

/// Adds `plugin`'s virtual folder; a scheme that another folder owns already (the first to register it keeps it) is
/// refused with that folder's plugin.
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

/// The plugin and folder id owning `scheme` (lowercase, without `://`).
pub fn by_scheme(scheme: &str) -> Option<(String, String)> {
    read(|t| t.iter().find(|e| e.folder.scheme == scheme).map(|e| (e.plugin.clone(), e.folder.id.clone())))
}

/// Removes `plugin`'s virtual folders with these ids (all of them: `None`).
pub fn remove(plugin: &str, ids: Option<&[String]>) {
    write(|t| t.retain(|e| !(e.plugin == plugin && ids.is_none_or(|ids| ids.contains(&e.folder.id)))));
}

pub fn clear() {
    write(Vec::clear);
}

/// What a virtual folder path names, while its plugin runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Info {
    pub plugin: String,
    /// The folder's title (translated).
    pub title: String,
    /// The path's argument; may be empty.
    pub argument: String,
    /// Id of the plugin's icon; empty: none.
    pub icon: String,
    /// The list shows the "Folder" column.
    pub folder_column: bool,
    /// The items can be changed (deleted, cut, renamed) through their real paths.
    pub editable: bool,
    /// First show: sort column as `TAB_SET_SORT` names it (empty: unchanged), `SORT_*`, the id of a plugin column to
    /// group by (empty: unchanged) and `VIEW_*` (`VIEW_DEFAULT`: unchanged).
    pub sort: String,
    pub sort_order: u32,
    pub group_by: String,
    pub view: u32,
    /// API 0.9: the scheme of its addresses and what joins their segments; empty for API 0.4–0.8.
    pub scheme: String,
    pub separator: String,
    /// API 0.9: visited levels are kept and shown again without asking ([`VIRTUAL_CACHE`]).
    pub cache: bool,
}

impl Info {
    /// What the tab and the window title call it: the argument's last part, else the folder's title.
    pub fn name(&self) -> &str {
        self.argument.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or(&self.title)
    }
}

fn find<'a>(t: &'a [Entry], parts: &PluginFolder<'_>) -> Option<&'a Entry> {
    t.iter().find(|e| e.plugin == parts.plugin && e.folder.id == parts.folder)
}

/// The virtual folder `path` names, if its plugin registered it.
pub fn info(path: &Path) -> Option<Info> {
    let parts = virtual_folder::plugin_folder(path)?;
    let mut info = read(|t| {
        let e = find(t, &parts)?;
        Some(Info {
            plugin: e.plugin.clone(),
            title: e.folder.title.clone(),
            argument: parts.argument.to_owned(),
            icon: e.folder.icon.clone(),
            folder_column: e.folder.flags & VIRTUAL_FOLDER_COLUMN != 0,
            editable: e.folder.flags & VIRTUAL_EDITABLE != 0,
            sort: e.folder.sort.clone(),
            sort_order: e.folder.sort_order,
            group_by: e.folder.group_by.clone(),
            view: e.folder.view,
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

/// The id of the profile that virtual file system `path` gives the levels that name none.
pub fn profile_id(path: &Path) -> Option<String> {
    let parts = virtual_folder::plugin_folder(path)?;
    read(|t| find(t, &parts).map(|e| e.folder.profile.clone()))
}

/// The id of the node type of the root that `path` lies in.
pub fn root_type(path: &Path) -> Option<String> {
    let parts = virtual_folder::vfs_level(path)?;
    read(|t| find(t, &parts).map(|e| e.folder.node_type.clone()))
}

/// What a plugin lists in its virtual folder.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Listed {
    /// The items' full paths.
    pub paths: Vec<String>,
    /// The status bar text.
    pub status: String,
    /// Full paths to select after loading (replacing the selection); empty: none.
    pub selected: Vec<String>,
}

/// Whether the list shows the "Folder" column in virtual folder `path`.
pub fn shows_folder_column(path: &Path) -> bool {
    let Some(parts) = virtual_folder::plugin_folder(path) else { return false };
    read(|t| find(t, &parts).is_some_and(|e| e.folder.flags & VIRTUAL_FOLDER_COLUMN != 0))
}

/// What tabs and the window title call virtual folder `path` ([`Info::name`]); while its plugin does not run, the
/// argument's last part or the folder's id.
pub fn name(path: &Path) -> Option<String> {
    let parts = virtual_folder::plugin_folder(path)?;
    if parts.chain {
        // A level: the title its plugin gave it, else its last segment, else the folder's title.
        let titled = super::vfs::levels::title(path.to_str()?);
        let last = || filemar_core::chain::last(parts.argument).map(std::borrow::Cow::into_owned);
        let top = || info(path).map_or_else(|| parts.folder.to_owned(), |i| i.title);
        return Some(titled.or_else(last).unwrap_or_else(top));
    }
    Some(match info(path) {
        Some(info) => info.name().to_owned(),
        None => parts.argument.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or(parts.folder).to_owned(),
    })
}

/// The plugin's icon of virtual folder `path` (tab, address bar), if it has one.
pub fn icon(path: &Path, window: &gpui::Window, cx: &gpui::App) -> Option<crate::icons::Icon> {
    let info = info(path).filter(|i| !i.icon.is_empty())?;
    let shared = crate::shared::Shared::get(cx);
    let set = shared.plugins.view.icon(&info.plugin, &info.icon)?;
    let dark = crate::theme::palette(shared.settings.theme, window).dark;
    Some(set.at(crate::theme::metrics::ICON_SMALL, window.scale_factor(), dark))
}

/// The items of virtual folder `path`, from its plugin (`reason`: `PROVIDE_FIRST` when the list shows the folder for
/// the first time, else `PROVIDE_REFRESH`). Blocks the calling worker until the plugin answered or its call timed
/// out.
pub fn list(path: &Path, reason: u32) -> Result<Listed, String> {
    let Some(parts) = virtual_folder::plugin_folder(path) else { return Err(String::new()) };
    let registered = read(|t| find(t, &parts).is_some());
    let client = super::providers::client();
    let (true, Some(client)) = (registered, client) else {
        return Err(filemar_core::tf!("This folder belongs to the plugin “{}”, which is not running.", parts.plugin));
    };
    let request = ProvideRequest {
        provider: parts.folder.to_owned(),
        kind: PROVIDER_FOLDER,
        path: path.to_string_lossy().into_owned(),
        argument: parts.argument.to_owned(),
        reason,
        ..ProvideRequest::default()
    };
    match client.provide(parts.plugin, request) {
        Some(Provided::Items { paths, status, selected }) => Ok(Listed { paths, status, selected }),
        _ => Err(filemar_core::tf!("The plugin “{}” did not list this folder.", parts.plugin)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_virtual_folder_is_named_by_its_argument() {
        let folder = VirtualFolder { id: "tag-view".into(), title: "Tag".into(), ..VirtualFolder::default() };
        add("tags-test", folder).unwrap();
        let info = info(Path::new("::Plugin:tags-test/tag-view/Work/2026")).unwrap();
        assert_eq!((info.name(), info.title.as_str()), ("2026", "Tag"));
        let plain = super::info(Path::new("::Plugin:tags-test/tag-view")).unwrap();
        assert_eq!(plain.name(), "Tag");
        assert!(!plain.editable);
        let flags = VIRTUAL_EDITABLE;
        add("tags-test", VirtualFolder { id: "edit".into(), title: "E".into(), flags, ..VirtualFolder::default() })
            .unwrap();
        assert!(super::info(Path::new("::Plugin:tags-test/edit/x")).is_some_and(|i| i.editable));
        remove("tags-test", None);
        assert!(super::info(Path::new("::Plugin:tags-test/tag-view")).is_none());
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
