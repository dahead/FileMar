//! The plugins' virtual folders (API 0.4, `::Plugin:<plugin>/<folder>[/<argument>]`): which exist, what they are
//! called (tabs, address bar, window title) and listing them – the list's loader asks the plugin for the items'
//! paths on its worker thread (`PROVIDER_FOLDER`), never on the UI thread. The table is process-wide like the
//! providers', so workers and title code read it without the UI.

use filemar_core::virtual_folder::{self, PluginFolder};
use filemar_plugin_api::abi::{PROVIDER_FOLDER, VIRTUAL_FOLDER_COLUMN};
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

pub fn add(plugin: &str, folder: VirtualFolder) {
    write(|t| {
        t.retain(|e| !(e.plugin == plugin && e.folder.id == folder.id));
        t.push(Entry { plugin: plugin.to_owned(), folder });
    });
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
    read(|t| {
        let e = find(t, &parts)?;
        Some(Info {
            plugin: e.plugin.clone(),
            title: e.folder.title.clone(),
            argument: parts.argument.to_owned(),
            icon: e.folder.icon.clone(),
            folder_column: e.folder.flags & VIRTUAL_FOLDER_COLUMN != 0,
        })
    })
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
    Some(match info(path) {
        Some(info) => info.name().to_owned(),
        None => parts.argument.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or(parts.folder).to_owned(),
    })
}

/// The plugin's icon of virtual folder `path` (tab, address bar), if it has one.
pub fn icon(path: &Path, cx: &gpui::App) -> Option<crate::icons::Icon> {
    let info = info(path).filter(|i| !i.icon.is_empty())?;
    crate::shared::Shared::get(cx).plugins.view.icon(&info.plugin, &info.icon).cloned()
}

/// The items of virtual folder `path` (full paths) and its status bar text, from its plugin. Blocks the calling
/// worker until the plugin answered or its call timed out.
pub fn list(path: &Path) -> Result<(Vec<String>, String), String> {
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
        ..ProvideRequest::default()
    };
    match client.provide(parts.plugin, request) {
        // The preselection (`selected`) is applied from work package 9 on.
        Some(Provided::Items { paths, status, .. }) => Ok((paths, status)),
        _ => Err(filemar_core::tf!("The plugin “{}” did not list this folder.", parts.plugin)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_virtual_folder_is_named_by_its_argument() {
        let folder = VirtualFolder { id: "tag-view".into(), title: "Tag".into(), ..VirtualFolder::default() };
        add("tags-test", folder);
        let info = info(Path::new("::Plugin:tags-test/tag-view/Work/2026")).unwrap();
        assert_eq!((info.name(), info.title.as_str()), ("2026", "Tag"));
        let plain = super::info(Path::new("::Plugin:tags-test/tag-view")).unwrap();
        assert_eq!(plain.name(), "Tag");
        remove("tags-test", None);
        assert!(super::info(Path::new("::Plugin:tags-test/tag-view")).is_none());
    }
}
