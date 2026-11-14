//! The plugins' providers: icons and thumbnails for the icon workers, previews for the preview workers, Properties
//! sections for the Properties dialog's worker, and the content of a file's tab for its worker. The table is
//! process-wide so those threads can read it without the UI. Each request about a file is a job of its plugin
//! with one answer; asking blocks the calling worker (never the UI thread) until the plugin answered, stopped, or
//! was found not to respond (it does not answer the heartbeat).

use filemar_plugin_api::abi::{
    PROVIDE_FOLDERS, PROVIDER_ICON, PROVIDER_PREVIEW, PROVIDER_PROPERTIES, PROVIDER_THUMBNAIL, PROVIDER_VIEWER,
};
use filemar_plugin_host::client::{Answer, FileAsk, JobMsg, Provider, ProviderClient};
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

/// Asks `plugin` about a file and waits for its answer, as long as the plugin takes; `None` when it does not
/// answer: it is not running, refused, handed over nothing, does not respond (it stopped answering the heartbeat)
/// or stops while this waits. Blocks the calling worker.
fn wait(client: &ProviderClient, plugin: &str, ask: FileAsk) -> Option<Answer> {
    let (_, answers) = client.file_job(plugin, ask);
    loop {
        match answers.recv().ok()? {
            JobMsg::Answer { answer, .. } => return answer,
            JobMsg::Progress(_) => {}
        }
    }
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn image(answer: Answer) -> Option<filemar_platform::Image> {
    match answer {
        Answer::Image { width, height, rgba } => Some(filemar_platform::Image { width, height, rgba: rgba.0 }),
        _ => None,
    }
}

/// A plugin's icon for the file type `ext` (straight RGBA). Blocks the calling worker.
pub fn icon(ext: &str, pixels: u32) -> Option<filemar_platform::Image> {
    let (client, plugin, provider) = find(PROVIDER_ICON, ext, false)?;
    image(wait(&client, &plugin, FileAsk::Icon { provider, extension: ext.to_owned(), pixels })?)
}

/// A plugin's thumbnail of the file `path` (straight RGBA). Blocks the calling worker.
pub fn thumbnail(path: &Path, ext: &str, pixels: u32) -> Option<filemar_platform::Image> {
    let (client, plugin, provider) = find(PROVIDER_THUMBNAIL, ext, false)?;
    image(wait(&client, &plugin, FileAsk::Thumbnail { provider, path: text(path), pixels })?)
}

/// A plugin's preview of `path`: [`Answer::Image`] or [`Answer::Document`]. Blocks the calling worker.
pub fn preview(path: &Path, ext: &str, dir: bool) -> Option<Answer> {
    let (client, plugin, provider) = find(PROVIDER_PREVIEW, ext, dir)?;
    wait(&client, &plugin, FileAsk::Preview { provider, path: text(path) })
}

/// Whether a plugin shows files of the extension `ext` in a tab of their own (API 0.7). Cheap; nothing is asked.
pub fn has_viewer(ext: &str) -> bool {
    !ext.is_empty() && has(PROVIDER_VIEWER, ext, false)
}

/// What the plugin that shows `path` in a tab shows there: [`Answer::Text`], [`Answer::Document`] or
/// [`Answer::Error`]; `refresh`: the user reloads the tab. `None`: no such plugin, or it did not answer. Blocks
/// the calling worker.
pub fn viewer(path: &Path, refresh: bool) -> Option<Answer> {
    let (client, plugin, provider) = find(PROVIDER_VIEWER, &ext_of(path), false)?;
    wait(&client, &plugin, FileAsk::Viewer { provider, path: text(path), refresh })
}

/// Has the plugin that shows `path` in a tab write `text` to it: [`Answer::Done`] or [`Answer::Error`]. `None`:
/// no such plugin, or it did not answer. Blocks the calling worker.
pub fn save(path: &Path, text: String) -> Option<Answer> {
    let (client, plugin, provider) = find(PROVIDER_VIEWER, &ext_of(path), false)?;
    wait(&client, &plugin, FileAsk::Save { provider, path: self::text(path), text })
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
    let paths: Vec<String> = paths.iter().map(|p| text(p)).collect();
    askers
        .into_iter()
        .filter_map(|(client, plugin, provider)| {
            let ask = FileAsk::Properties { provider: provider.id, path: text(path), paths: paths.clone() };
            match wait(&client, &plugin, ask)? {
                Answer::Rows(rows) if !rows.is_empty() => Some((provider.title, rows)),
                _ => None,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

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
