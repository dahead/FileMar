//! The plugins' providers (API 0.3): icons and thumbnails for the icon workers, previews for the preview workers,
//! Properties sections for the Properties dialog's worker, and (API 0.7) the content of a file's tab for its worker. The table is process-wide so those threads can read it
//! without the UI; asking a provider blocks the calling worker (never the UI thread) until the plugin answered,
//! stopped, or was found not to respond (it does not answer the heartbeat).

use filemar_plugin_api::abi::{
    PROVIDE_FOLDERS, PROVIDER_ICON, PROVIDER_PROPERTIES, PROVIDER_THUMBNAIL, PROVIDER_VIEWER,
};
use filemar_plugin_host::client::{ProvideRequest, Provided, Provider, ProviderClient};
use std::path::{Path, PathBuf};
use std::sync::{PoisonError, RwLock};

struct Entry {
    plugin: String,
    provider: Provider,
}

#[derive(Default)]
struct Table {
    client: Option<ProviderClient>,
    entries: Vec<Entry>,
}

static TABLE: RwLock<Table> = RwLock::new(Table { client: None, entries: Vec::new() });

fn read<R>(f: impl FnOnce(&Table) -> R) -> R {
    f(&TABLE.read().unwrap_or_else(PoisonError::into_inner))
}

fn write(f: impl FnOnce(&mut Table)) {
    f(&mut TABLE.write().unwrap_or_else(PoisonError::into_inner));
}

/// The plugin host's handle (`None`: no host).
pub fn set_client(client: Option<ProviderClient>) {
    write(|t| t.client = client);
}

/// The handle to ask plugins with, while the host runs.
pub fn client() -> Option<ProviderClient> {
    read(|t| t.client.clone())
}

/// Adds a provider; true when it changes icons or thumbnails (cached images must be made again).
pub fn add(plugin: &str, provider: Provider) -> bool {
    let images = matches!(provider.kind, PROVIDER_ICON | PROVIDER_THUMBNAIL);
    write(|t| {
        t.entries.retain(|e| !(e.plugin == plugin && e.provider.id == provider.id));
        t.entries.push(Entry { plugin: plugin.to_owned(), provider });
    });
    images
}

/// Removes `plugin`'s providers with these ids (all of them: `None`); true when icons or thumbnails change.
pub fn remove(plugin: &str, ids: Option<&[String]>) -> bool {
    let mut images = false;
    write(|t| {
        t.entries.retain(|e| {
            let gone = e.plugin == plugin && ids.is_none_or(|ids| ids.contains(&e.provider.id));
            images |= gone && matches!(e.provider.kind, PROVIDER_ICON | PROVIDER_THUMBNAIL);
            !gone
        });
    });
    images
}

/// Removes every provider.
pub fn clear() -> bool {
    let mut images = false;
    write(|t| {
        images = t.entries.iter().any(|e| matches!(e.provider.kind, PROVIDER_ICON | PROVIDER_THUMBNAIL));
        t.entries.clear();
    });
    images
}

fn applies(p: &Provider, kind: u32, ext: &str, dir: bool) -> bool {
    p.kind == kind
        && if dir {
            p.flags & PROVIDE_FOLDERS != 0
        } else {
            p.extensions.is_empty() || p.extensions.iter().any(|e| e.eq_ignore_ascii_case(ext))
        }
}

/// The first provider of `kind` for an item: (plugin, provider id) and the client to ask it.
fn find(kind: u32, ext: &str, dir: bool) -> Option<(ProviderClient, String, String)> {
    read(|t| {
        let entry = t.entries.iter().find(|e| applies(&e.provider, kind, ext, dir))?;
        Some((t.client.clone()?, entry.plugin.clone(), entry.provider.id.clone()))
    })
}

/// Whether some plugin provides `kind` for the item (cheap; nothing is asked).
pub fn has(kind: u32, ext: &str, dir: bool) -> bool {
    read(|t| t.client.is_some() && t.entries.iter().any(|e| applies(&e.provider, kind, ext, dir)))
}

pub fn ext_of(path: &Path) -> String {
    path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}

/// A plugin's answer for a file (`kind`: `PROVIDER_*`; `path` empty for type icons). Blocks the calling worker.
pub fn ask(kind: u32, path: &Path, ext: &str, dir: bool, pixels: u32) -> Option<Provided> {
    let (client, plugin, provider) = find(kind, ext, dir)?;
    let request = ProvideRequest {
        provider,
        kind,
        path: path.to_string_lossy().into_owned(),
        extension: ext.to_owned(),
        pixels,
        ..ProvideRequest::default()
    };
    client.provide(&plugin, request)
}

/// Whether a plugin shows files of the extension `ext` in a tab of their own (API 0.7). Cheap; nothing is asked.
pub fn has_viewer(ext: &str) -> bool {
    !ext.is_empty() && has(PROVIDER_VIEWER, ext, false)
}

/// Asks the plugin that shows `path` in a tab: its content (`reason` `PROVIDE_FIRST` / `PROVIDE_REFRESH`) or to save
/// `text` (`PROVIDE_SAVE`). `None`: no such plugin, or it did not answer. Blocks the calling worker.
pub fn ask_viewer(path: &Path, reason: u32, text: String) -> Option<Provided> {
    let ext = ext_of(path);
    let (client, plugin, provider) = find(PROVIDER_VIEWER, &ext, false)?;
    let request = ProvideRequest {
        provider,
        kind: PROVIDER_VIEWER,
        path: path.to_string_lossy().into_owned(),
        extension: ext,
        reason,
        text,
        ..ProvideRequest::default()
    };
    client.provide(&plugin, request)
}

/// An icon or thumbnail image from a plugin (straight RGBA).
pub fn image(kind: u32, path: &Path, ext: &str, pixels: u32) -> Option<filemar_platform::Image> {
    match ask(kind, path, ext, false, pixels)? {
        Provided::Image { width, height, rgba } => Some(filemar_platform::Image { width, height, rgba }),
        _ => None,
    }
}

/// The Properties sections of the plugins for item `path` of the dialog showing `paths`: (title, rows). Asks
/// every plugin that provides one, one after the other. Blocks the calling worker.
pub fn properties(path: &Path, dir: bool, paths: &[PathBuf]) -> Vec<(String, Vec<(String, String)>)> {
    let ext = ext_of(path);
    let askers: Vec<(ProviderClient, String, Provider)> = read(|t| {
        let Some(client) = &t.client else { return Vec::new() };
        t.entries
            .iter()
            .filter(|e| applies(&e.provider, PROVIDER_PROPERTIES, &ext, dir))
            .map(|e| (client.clone(), e.plugin.clone(), e.provider.clone()))
            .collect()
    });
    let paths: Vec<String> = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    askers
        .into_iter()
        .filter_map(|(client, plugin, provider)| {
            let request = ProvideRequest {
                provider: provider.id.clone(),
                kind: PROVIDER_PROPERTIES,
                path: path.to_string_lossy().into_owned(),
                extension: ext.clone(),
                pixels: 0,
                paths: paths.clone(),
                ..ProvideRequest::default()
            };
            match client.provide(&plugin, request)? {
                Provided::Rows(rows) if !rows.is_empty() => Some((provider.title, rows)),
                _ => None,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use filemar_plugin_api::abi::PROVIDER_PREVIEW;

    #[test]
    fn providers_match_extensions_and_folders() {
        let md =
            Provider { id: "md".into(), kind: PROVIDER_PREVIEW, extensions: vec!["md".into()], ..Provider::default() };
        assert!(applies(&md, PROVIDER_PREVIEW, "MD", false));
        assert!(!applies(&md, PROVIDER_PREVIEW, "txt", false) && !applies(&md, PROVIDER_PREVIEW, "", true));
        let all = Provider { kind: PROVIDER_PROPERTIES, flags: PROVIDE_FOLDERS, ..Provider::default() };
        assert!(applies(&all, PROVIDER_PROPERTIES, "", true) && applies(&all, PROVIDER_PROPERTIES, "rs", false));
        assert!(!applies(&all, PROVIDER_ICON, "rs", false));
    }
}
