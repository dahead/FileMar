//! The children the node surfaces show (API 0.9, `abi::FmNodeContent`): read on a worker like a list reads them,
//! asked for a pane (`PLACE_PANE`), with their values as texts in the order of the surface's profile. A surface's
//! node and every node expanded in its tree are kept here – and held, so the plugin keeps them up to date with
//! `nodes_changed` – until the surface is registered again, removed or no window shows it any more.

use super::Key;
use crate::plugins::vfs::held::Hold;
use crate::shared::Repaint;
use filemar_plugin_api::abi::{NODE_HAS_CHILDREN, NODE_HIDDEN, PLACE_PANE};
use filemar_plugin_host::client::{Answer, AskWhat, JobMsg};
use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

/// Most children of one node a surface shows.
const MAX_NODES: usize = 10_000;
/// How often the worker looks whether filemar still runs the plugin.
const POLL: Duration = Duration::from_millis(250);

/// One child as a surface shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PaneNode {
    pub label: String,
    /// Its path ([`filemar_core::chain`]).
    pub path: String,
    pub node_type: String,
    pub container: bool,
    /// It expands in a tree.
    pub has_children: bool,
    /// Its values as texts, one per field of the surface's profile.
    pub values: Vec<String>,
}

/// What is known about the children of a node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Children {
    Loading,
    Nodes(Arc<[PaneNode]>),
    /// The plugin's message instead of children, or why they cannot be read.
    Message(String),
}

struct Entry {
    profile: String,
    children: Children,
    /// Counts the reads; a read's answer counts only while it is the newest.
    read: u64,
    _hold: Option<Hold>,
}

type Cache = HashMap<(Key, String), Entry>;

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);
static WAKER: OnceLock<Repaint> = OnceLock::new();

fn with<R>(f: impl FnOnce(&mut Cache) -> R) -> R {
    f(CACHE.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(HashMap::new))
}

/// How a read's answer wakes the windows (set once when the plugins start).
pub fn set_waker(waker: Repaint) {
    let _ = WAKER.set(waker);
}

fn wake() {
    if let Some(waker) = WAKER.get() {
        waker();
    }
}

/// The children of `path` for the surface `key` with the profile `profile` (empty: the root's); the first ask
/// starts reading them.
pub fn children(key: &Key, path: &str, profile: &str) -> Children {
    let start = with(|cache| {
        if let Some(entry) = cache.get(&(key.clone(), path.to_owned())) {
            return Err(entry.children.clone());
        }
        let hold = Hold::new(Path::new(path));
        let entry = Entry { profile: profile.to_owned(), children: Children::Loading, read: 1, _hold: hold };
        cache.insert((key.clone(), path.to_owned()), entry);
        Ok(())
    });
    match start {
        Err(known) => known,
        Ok(()) => {
            load(key.clone(), path.to_owned(), profile.to_owned(), 1, false);
            Children::Loading
        }
    }
}

/// The plugin said the children of `path` changed: the surfaces that show them read them again (showing what they
/// had meanwhile).
pub fn changed(plugin: &str, path: &str) {
    let reads: Vec<(Key, String, u64)> = with(|cache| {
        cache
            .iter_mut()
            .filter(|((key, at), _)| key.plugin == plugin && at == path)
            .map(|((key, _), entry)| {
                entry.read += 1;
                (key.clone(), entry.profile.clone(), entry.read)
            })
            .collect()
    });
    for (key, profile, read) in reads {
        load(key, path.to_owned(), profile, read, true);
    }
}

/// A node collapsed in the tree of `key`: its children are no longer kept.
pub fn collapse(key: &Key, path: &str) {
    with(|cache| cache.remove(&(key.clone(), path.to_owned())));
}

/// Drops everything kept for the surface `key` (its plugin hears of the nodes it no longer needs to update).
pub fn forget(key: &Key) {
    let dropped: Vec<Entry> = with(|cache| {
        let paths: Vec<(Key, String)> = cache.keys().filter(|(k, _)| k == key).cloned().collect();
        paths.iter().filter_map(|p| cache.remove(p)).collect()
    });
    // The holds are released outside the lock: releasing one tells the plugin.
    drop(dropped);
}

/// Reads the children of `path` on a worker and keeps them as read number `read`.
fn load(key: Key, path: String, profile: String, read: u64, refresh: bool) {
    let spawned = std::thread::Builder::new().name("plugin surface".into()).spawn(move || {
        let children = read_children(&key.plugin, &path, &profile, refresh);
        let Some(children) = children else { return };
        let stored = with(|cache| {
            let entry = cache.get_mut(&(key, path)).filter(|e| e.read == read)?;
            entry.children = children;
            Some(())
        });
        if stored.is_some() {
            wake();
        }
    });
    if let Err(e) = spawned {
        eprintln!("filemar: the nodes of a plugin's surface cannot be read: {e}");
    }
}

/// The children of the node `path`, their values in the order of `profile`'s fields; `None` when the plugin went
/// away meanwhile.
fn read_children(plugin: &str, path: &str, profile: &str, refresh: bool) -> Option<Children> {
    let client = crate::plugins::providers::client()?;
    let node = Path::new(path);
    let (_, ask) = crate::plugins::vfs::jobs::about(node, AskWhat::Children { refresh, place: PLACE_PANE })?;
    let fields: Vec<u32> = crate::plugins::vfs::profiles::of_level_named(node, profile)
        .map(|p| {
            let kind = |id: &String| crate::plugins::vfs::types::field_kind(plugin, id).unwrap_or(0);
            p.fields.iter().map(kind).collect()
        })
        .unwrap_or_default();
    let read = crate::plugins::vfs::jobs::read(&client, plugin, path, ask);
    let mut nodes: Vec<PaneNode> = Vec::new();
    let mut message = None;
    loop {
        let msg = match read.next(POLL) {
            Ok(msg) => msg,
            Err(RecvTimeoutError::Timeout) if crate::plugins::virtual_folders::info(node).is_some() => continue,
            Err(_) => return None,
        };
        let JobMsg::Answer { answer, done } = &*msg else { continue };
        match answer {
            Some(Answer::Nodes(list)) => {
                let shown = (0..list.len()).filter(|&i| u32::from(list.flags(i)) & NODE_HIDDEN == 0);
                for i in shown.take(MAX_NODES - nodes.len()) {
                    let mut child = path.to_owned();
                    for segment in list.chain(i).chain([list.id(i)]) {
                        filemar_core::chain::push(&mut child, segment);
                    }
                    let values = fields
                        .iter()
                        .enumerate()
                        .map(|(f, &kind)| {
                            let mut text = String::new();
                            crate::plugins::vfs::facts::value_text(list.value(i, f), kind, &mut text);
                            text
                        })
                        .collect();
                    nodes.push(PaneNode {
                        label: list.label(i).to_owned(),
                        path: child,
                        node_type: list.node_type(i).to_owned(),
                        container: list.is_container(i),
                        has_children: u32::from(list.flags(i)) & NODE_HAS_CHILDREN != 0,
                        values,
                    });
                }
            }
            Some(Answer::Message { text, .. }) => message = Some(text.clone()),
            Some(Answer::Error(error)) => message = Some(error.clone()),
            Some(_) | None => {}
        }
        if *done || answer.is_none() {
            break;
        }
    }
    Some(match message {
        Some(text) if nodes.is_empty() => Children::Message(text),
        _ => Children::Nodes(nodes.into()),
    })
}
