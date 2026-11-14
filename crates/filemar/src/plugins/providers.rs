//! The plugins' providers: icons and thumbnails for the icon workers, previews for the preview workers, Properties
//! sections for the Properties dialog's worker, and the content of a file's tab for its worker. The table is
//! process-wide so those threads can read it without the UI. Each request about a file is a job of its plugin
//! with one answer; asking blocks the calling worker (never the UI thread) until the plugin answered, stopped, or
//! was found not to respond (it does not answer the heartbeat).

use super::waits;
use filemar_plugin_api::abi::{
    PROVIDE_FOLDERS, PROVIDER_ICON, PROVIDER_PREVIEW, PROVIDER_PROPERTIES, PROVIDER_THUMBNAIL, PROVIDER_VIEWER,
};
use filemar_plugin_host::client::{Answer, FileAsk, JobControl, JobMsg, Provider, ProviderClient};
use std::path::{Path, PathBuf};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{PoisonError, RwLock};
use std::time::Duration;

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

/// What a request is about: a real file or folder, or a node with contents. A node is asked about by the rule
/// for real files – the provider is found by the extension of the node's label – and only of plugins of API 0.9,
/// which read what it holds with the host's `read`.
#[derive(Clone, Copy, Debug)]
pub struct About<'a> {
    /// The full path of the file, or the path of the node.
    pub path: &'a Path,
    /// Lowercase, without the dot: of the file's name, or of the node's label.
    pub ext: &'a str,
    pub dir: bool,
    pub node: bool,
}

impl<'a> About<'a> {
    pub fn file(path: &'a Path, ext: &'a str, dir: bool) -> About<'a> {
        About { path, ext, dir, node: false }
    }

    pub fn node(path: &'a Path, ext: &'a str) -> About<'a> {
        About { path, ext, dir: false, node: true }
    }

    fn text(&self) -> String {
        self.path.to_string_lossy().into_owned()
    }
}

/// The plugin has as many requests of the kind open as it may: it is not asked now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Busy;

/// How often a wait looks whether it should go on.
const POLL: Duration = Duration::from_millis(50);

fn applies(p: &Provider, kind: u32, about: &About) -> bool {
    p.kind == kind
        && (p.nodes || !about.node)
        && if about.dir {
            p.flags & PROVIDE_FOLDERS != 0
        } else {
            p.extensions.is_empty() || p.extensions.iter().any(|e| e.eq_ignore_ascii_case(about.ext))
        }
}

/// The first provider of `kind` for an item: (plugin, provider id) and the client to ask it.
fn find(kind: u32, about: &About) -> Option<(ProviderClient, String, String)> {
    read(|t| {
        let entry = t.entries.iter().find(|e| applies(&e.provider, kind, about))?;
        Some((t.client.clone()?, entry.plugin.clone(), entry.provider.id.clone()))
    })
}

/// Whether some plugin provides `kind` for the item (cheap; nothing is asked).
pub fn has(kind: u32, about: &About) -> bool {
    read(|t| t.client.is_some() && t.entries.iter().any(|e| applies(&e.provider, kind, about)))
}

pub fn ext_of(path: &Path) -> String {
    path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}

/// Asks `plugin` and waits for its answer, as long as the plugin takes; `Ok(None)` when it does not answer: it is
/// not running, refused, handed over nothing, does not respond (it stopped answering the heartbeat), stops while
/// this waits, `stop` became true (the reason of the wait is gone) or the user gave the wait up in the status
/// bar – the plugin then hears that the job is cancelled. While the plugin has a request of the kind open, this
/// one waits its turn (`queue`) or is not asked (`Busy`). Blocks the calling worker.
fn wait(
    client: &ProviderClient,
    plugin: &str,
    ask: FileAsk,
    stop: &dyn Fn() -> bool,
    queue: bool,
) -> Result<Option<Answer>, Busy> {
    let kind = match ask {
        FileAsk::Icon { .. } => 0,
        FileAsk::Thumbnail { .. } => 1,
        FileAsk::Preview { .. } => 2,
        FileAsk::Properties { .. } => 3,
        FileAsk::Viewer { .. } | FileAsk::Save { .. } => 4,
    };
    let _slot = loop {
        match waits::Slot::take(plugin, kind) {
            Some(slot) => break slot,
            None if !queue => return Err(Busy),
            None if stop() => return Ok(None),
            None => std::thread::sleep(POLL),
        }
    };
    let waiting = waits::Wait::new(plugin);
    let (call, answers) = client.file_job(plugin, ask);
    loop {
        if stop() || waiting.given_up() {
            client.control_job(call, JobControl::Cancel);
            return Ok(None);
        }
        match answers.recv_timeout(POLL) {
            Ok(JobMsg::Answer { answer, .. }) => return Ok(answer),
            Ok(JobMsg::Progress(progress)) => waiting.progress(&progress),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(None),
        }
    }
}

/// [`wait`] that waits its turn.
fn queued(client: &ProviderClient, plugin: &str, ask: FileAsk, stop: &dyn Fn() -> bool) -> Option<Answer> {
    wait(client, plugin, ask, stop, true).ok().flatten()
}

fn image(answer: Answer) -> Option<filemar_platform::Image> {
    match answer {
        Answer::Image { width, height, rgba } => Some(filemar_platform::Image { width, height, rgba: rgba.0 }),
        _ => None,
    }
}

/// A plugin's icon for the file type `ext` (straight RGBA). Blocks the calling worker.
pub fn icon(ext: &str, pixels: u32) -> Result<Option<filemar_platform::Image>, Busy> {
    let Some((client, plugin, provider)) = find(PROVIDER_ICON, &About::file(Path::new(""), ext, false)) else {
        return Ok(None);
    };
    let ask = FileAsk::Icon { provider, extension: ext.to_owned(), pixels };
    Ok(wait(&client, &plugin, ask, &|| false, false)?.and_then(image))
}

/// A plugin's thumbnail of the file or node (straight RGBA); `stop`: its list shows another folder. Blocks the
/// calling worker.
pub fn thumbnail(about: &About, pixels: u32, stop: &dyn Fn() -> bool) -> Result<Option<filemar_platform::Image>, Busy> {
    let Some((client, plugin, provider)) = find(PROVIDER_THUMBNAIL, about) else { return Ok(None) };
    let ask = FileAsk::Thumbnail { provider, path: about.text(), pixels };
    Ok(wait(&client, &plugin, ask, stop, false)?.and_then(image))
}

/// A plugin's preview of the file, folder or node: [`Answer::Image`] or [`Answer::Document`]; `stop`: the
/// selection moved on. Blocks the calling worker.
pub fn preview(about: &About, stop: &dyn Fn() -> bool) -> Option<Answer> {
    let (client, plugin, provider) = find(PROVIDER_PREVIEW, about)?;
    queued(&client, &plugin, FileAsk::Preview { provider, path: about.text() }, stop)
}

/// Whether a plugin shows files of the extension `ext` in a tab of their own (API 0.7). Cheap; nothing is asked.
pub fn has_viewer(ext: &str) -> bool {
    !ext.is_empty() && has(PROVIDER_VIEWER, &About::file(Path::new(""), ext, false))
}

/// What the plugin that shows the file or node in a tab shows there: [`Answer::Text`], [`Answer::Document`] or
/// [`Answer::Error`]; `refresh`: the user reloads the tab; `stop`: the tab closed. `None`: no such plugin, or it
/// did not answer. Blocks the calling worker.
pub fn viewer(about: &About, refresh: bool, stop: &dyn Fn() -> bool) -> Option<Answer> {
    let (client, plugin, provider) = find(PROVIDER_VIEWER, about)?;
    queued(&client, &plugin, FileAsk::Viewer { provider, path: about.text(), refresh }, stop)
}

/// Has the plugin that shows the file or node in a tab write `text` to it: [`Answer::Done`] or
/// [`Answer::Error`]. `None`: no such plugin, or it did not answer. Blocks the calling worker.
pub fn save(about: &About, text: String) -> Option<Answer> {
    let (client, plugin, provider) = find(PROVIDER_VIEWER, about)?;
    queued(&client, &plugin, FileAsk::Save { provider, path: about.text(), text }, &|| false)
}

/// The Properties sections of the plugins for the item of the dialog showing `paths`: (title, rows). Asks every
/// plugin that provides one, one after the other; `stop`: the dialog closed. Blocks the calling worker.
pub fn properties(about: &About, paths: &[PathBuf], stop: &dyn Fn() -> bool) -> Vec<(String, Vec<(String, String)>)> {
    let askers: Vec<(ProviderClient, String, Provider)> = read(|t| {
        let Some(client) = &t.client else { return Vec::new() };
        t.entries
            .iter()
            .filter(|e| applies(&e.provider, PROVIDER_PROPERTIES, about))
            .map(|e| (client.clone(), e.plugin.clone(), e.provider.clone()))
            .collect()
    });
    let paths: Vec<String> = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    askers
        .into_iter()
        .filter_map(|(client, plugin, provider)| {
            let ask = FileAsk::Properties { provider: provider.id, path: about.text(), paths: paths.clone() };
            match queued(&client, &plugin, ask, stop)? {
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
        let file = |ext, dir| About::file(Path::new("/a"), ext, dir);
        assert!(applies(&md, PROVIDER_PREVIEW, &file("MD", false)));
        assert!(
            !applies(&md, PROVIDER_PREVIEW, &file("txt", false)) && !applies(&md, PROVIDER_PREVIEW, &file("", true))
        );
        let all = Provider { kind: PROVIDER_PROPERTIES, flags: PROVIDE_FOLDERS, ..Provider::default() };
        assert!(
            applies(&all, PROVIDER_PROPERTIES, &file("", true))
                && applies(&all, PROVIDER_PROPERTIES, &file("rs", false))
        );
        assert!(!applies(&all, PROVIDER_ICON, &file("rs", false)));
        // A node is asked about by the extension of its label, of plugins of API 0.9 only.
        let node = About::node(Path::new("::Plugin:p/r/x"), "md");
        assert!(!applies(&md, PROVIDER_PREVIEW, &node));
        assert!(applies(&Provider { nodes: true, ..md }, PROVIDER_PREVIEW, &node));
    }
}
