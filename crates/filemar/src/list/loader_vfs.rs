//! Reading a plugin's folder on the loader's worker thread. A container of a plugin's root (API 0.9) is described
//! once per visit (title, address, status, profile, nodes to select) and its children are read through a shared
//! job ([`crate::plugins::vfs::jobs`]): their batches stream into the list as they come. The path lists of API
//! 0.4–0.8 become nodes that stand for real files. A node that stands for a real file gets its size, times and
//! attributes from the disk; any other node has none – what it has are the values of its fields.

use super::level::{LevelBatch, LevelHead};
use super::loader::Msg;
use filemar_core::listing::sort::{self, SortOrder};
use filemar_core::listing::{
    ATTR_DIRECTORY, ATTR_HIDDEN, ATTR_LINK, ItemMeta, Listing, MISSING_CREATED, MISSING_MODIFIED, MISSING_SIZE,
};
use filemar_core::virtual_folder;
use filemar_plugin_api::abi::{NODE_HIDDEN, PLACE_LIST};
use filemar_plugin_host::client::{Answer, AskWhat, IS_CONTAINER, JobMsg, NodeList, NodeParts, Value};
use std::collections::HashSet;
use std::hash::{BuildHasher, Hash, Hasher, RandomState};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender};
use std::time::Duration;

/// How often a waiting read looks whether the list left.
const POLL: Duration = Duration::from_millis(50);

/// Lists a plugin's virtual folder of either kind.
pub(super) fn read(
    folder: &Path,
    reason: u32,
    query: Option<&str>,
    sorted: Option<SortOrder>,
    tx: &Sender<Msg>,
    stop: &AtomicBool,
    wake: &super::loader::Wake,
) {
    if virtual_folder::vfs_level(folder).is_some() {
        read_level(folder, reason, query, sorted, tx, stop, wake);
    } else {
        read_paths(folder, reason, sorted, tx, stop);
    }
}

/// What the listing keeps of a node: the disk's size, times and attributes when its value of the field
/// `path_field` names a real file, else what its plugin says.
fn meta_of(list: &NodeList, i: usize, path_field: Option<usize>) -> ItemMeta {
    if let Some(Value::Text(real)) = path_field.map(|field| list.value(i, field))
        && let Some(meta) = disk_meta(Path::new(real))
    {
        return meta;
    }
    plugin_meta(list, i)
}

/// What the listing keeps of a node as the plugin gave it (no disk access: callable on the UI thread): a container
/// is entered like a folder; size and times are not a node's – it has the values of its fields.
pub(super) fn plugin_meta(list: &NodeList, i: usize) -> ItemMeta {
    let mut attrs = if list.is_container(i) { ATTR_DIRECTORY } else { 0 };
    if u32::from(list.flags(i)) & NODE_HIDDEN != 0 {
        attrs |= ATTR_HIDDEN;
    }
    ItemMeta { attrs, missing: MISSING_SIZE | MISSING_MODIFIED | MISSING_CREATED, ..ItemMeta::default() }
}

fn disk_meta(path: &Path) -> Option<ItemMeta> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    let mut item = filemar_core::dir_reader::meta_from_std(&meta);
    if meta.is_symlink() {
        item.attrs |= ATTR_LINK;
        if path.is_dir() {
            item.attrs |= ATTR_DIRECTORY;
        }
    }
    Some(item)
}

/// The listing of `list`'s nodes (labels as names), in its order.
fn listing_of(list: &NodeList, path_field: Option<usize>, stop: &AtomicBool) -> Option<Listing> {
    let mut listing = Listing::with_capacity(list.len());
    for i in 0..list.len() {
        if i % 1024 == 0 && stop.load(Ordering::Relaxed) {
            return None;
        }
        listing.push_str(list.label(i), meta_of(list, i, path_field));
    }
    Some(listing)
}

/// Sends a whole listing: sorted as one message, else as one batch.
fn send_listing(listing: Listing, sorted: Option<SortOrder>, tx: &Sender<Msg>) {
    match sorted {
        Some(order_by) => {
            let mut order: Vec<u32> = (0..listing.len() as u32).collect();
            sort::sort_indices(&listing, &mut order, order_by);
            let _ = tx.send(Msg::Complete { listing, order, sort: order_by });
        }
        None => {
            let _ = tx.send(Msg::Batch(listing));
        }
    }
}

/// API 0.4–0.8: the plugin names full paths; those that exist become nodes that stand for them.
fn read_paths(folder: &Path, reason: u32, sorted: Option<SortOrder>, tx: &Sender<Msg>, stop: &AtomicBool) {
    let listed = match crate::plugins::virtual_folders::list(folder, reason) {
        Ok(listed) => listed,
        Err(e) => {
            let _ = tx.send(Msg::Done(Err(e)));
            return;
        }
    };
    let mut entries = NodeList::default();
    entries.reserve_exact(listed.paths.len(), listed.paths.iter().map(String::len).sum());
    let mut listing = Listing::with_capacity(listed.paths.len());
    for path in &listed.paths {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let p = Path::new(path);
        let (Some(name), Some(meta)) = (p.file_name(), disk_meta(p)) else { continue };
        let label = name.to_string_lossy();
        let flags = if meta.attrs & ATTR_DIRECTORY != 0 { IS_CONTAINER } else { 0 };
        entries.push(NodeParts { id: path, label: &label, flags, real_is_id: true, ..NodeParts::default() }, []);
        listing.push_os(name, meta);
    }
    entries.shrink_to_fit();
    let head = LevelHead { status: listed.status, selected: listed.selected, ..LevelHead::default() };
    let _ = tx.send(Msg::Level(LevelBatch { entries, head: Some(head) }));
    send_listing(listing, sorted, tx);
    let _ = tx.send(Msg::Done(Ok(())));
}

/// Nodes seen in one read, to refuse an answer that names one twice (two independent 64-bit hashes of each
/// chain and id).
struct Ids(HashSet<(u64, u64)>, RandomState, RandomState);

impl Ids {
    fn new() -> Ids {
        Ids(HashSet::new(), RandomState::new(), RandomState::new())
    }

    /// The id of the first node of `list` seen before.
    fn twice<'a>(&mut self, list: &'a NodeList) -> Option<&'a str> {
        self.0.reserve(list.len());
        let key = |i: usize, state: &RandomState| {
            let mut h = state.build_hasher();
            for segment in list.chain(i) {
                segment.hash(&mut h);
            }
            list.id(i).hash(&mut h);
            h.finish()
        };
        (0..list.len()).find(|&i| !self.0.insert((key(i, &self.1), key(i, &self.2)))).map(|i| list.id(i))
    }
}

/// The head of the container `folder`: its description – asked from the plugin on a visit (`first`) or when none
/// is known, else as last answered – and what its profile shows. `Err`: the message for the user (empty: the list
/// left).
fn head_of(folder: &Path, path: &str, first: bool, stop: &AtomicBool) -> Result<LevelHead, String> {
    use crate::plugins::vfs::{address, levels, profiles};
    let mut selected = Vec::new();
    let known = if first { None } else { levels::get(path) };
    let described = match known {
        Some(described) => described,
        None => {
            let level = address::describe(folder, &|| stop.load(Ordering::Relaxed))?.unwrap_or_default();
            selected = level.selected;
            let described = levels::Described {
                title: level.title,
                address: level.address,
                status: level.status,
                profile: level.profile,
            };
            levels::set(path, described.clone());
            described
        }
    };
    // What can be done in the container is a matter of its own type.
    let container_type = crate::plugins::vfs::kinds::of(folder, &|| stop.load(Ordering::Relaxed));
    let mut head = LevelHead { status: described.status, selected, container_type, ..LevelHead::default() };
    if let Some(level) = virtual_folder::vfs_level(folder) {
        head.show(level.plugin, profiles::of_level_named(folder, &described.profile).as_deref());
    }
    Ok(head)
}

/// API 0.9: describes and reads a level, streaming its batches; a reload collects them and sends them sorted.
/// With `query` the plugin is asked for the nodes below the container that match it (its search) instead of the
/// container's children: the place of each match shows in the Location column.
fn read_level(
    folder: &Path,
    reason: u32,
    query: Option<&str>,
    sorted: Option<SortOrder>,
    tx: &Sender<Msg>,
    stop: &AtomicBool,
    wake: &super::loader::Wake,
) {
    let fail = |text: String| {
        let _ = tx.send(Msg::Done(Err(text)));
    };
    let (Some(parts), Some(path)) = (virtual_folder::vfs_level(folder), folder.to_str()) else { return };
    let client = crate::plugins::providers::client();
    let (true, Some(client)) = (crate::plugins::virtual_folders::info(folder).is_some(), client) else {
        return fail(filemar_core::tf!("This folder belongs to the plugin “{}”, which is not running.", parts.plugin));
    };
    let not_listed = || filemar_core::tf!("The plugin “{}” did not list this folder.", parts.plugin);
    let first = reason == filemar_plugin_api::abi::PROVIDE_FIRST;
    let what = match query {
        Some(query) => AskWhat::Search { query: query.to_owned() },
        None => AskWhat::Children { refresh: !first, place: PLACE_LIST },
    };
    let Some((_, ask)) = crate::plugins::vfs::jobs::about(folder, what) else { return };
    // Both requests go out at once; the description is short and comes first.
    let read = crate::plugins::vfs::jobs::read(&client, parts.plugin, path, ask);
    let mut head = match head_of(folder, path, first, stop) {
        Ok(head) => Some(LevelHead { location_column: head.location_column || query.is_some(), ..head }),
        Err(text) if text.is_empty() => return,
        Err(text) => return fail(text),
    };
    let described = head.clone().map(|h| LevelHead { selected: Vec::new(), ..h }).unwrap_or_default();
    let path_field = described.path_field;
    let mut ids = Ids::new();
    // A reload sends everything at once, sorted.
    let mut whole = sorted.map(|_| (NodeList::default(), None::<LevelHead>));
    loop {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let msg = match read.next(POLL) {
            Ok(msg) => msg,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return fail(not_listed()),
        };
        let (data, done) = match &*msg {
            JobMsg::Progress(progress) => {
                let _ = tx.send(Msg::Progress(progress.clone()));
                wake();
                continue;
            }
            JobMsg::Answer { answer: Some(answer), done } => (answer, *done),
            JobMsg::Answer { answer: None, .. } => return fail(not_listed()),
        };
        match data {
            Answer::Nodes(list) => {
                if let Some(id) = ids.twice(list) {
                    return fail(filemar_core::tf!("The plugin “{}” listed the entry “{}” twice.", parts.plugin, id));
                }
                match &mut whole {
                    Some((all, kept)) => {
                        all.append((**list).clone());
                        if head.is_some() {
                            *kept = head.take();
                        }
                    }
                    None => {
                        let Some(listing) = listing_of(list, path_field, stop) else { return };
                        let _ = tx.send(Msg::Level(LevelBatch { entries: (**list).clone(), head: head.take() }));
                        let _ = tx.send(Msg::Batch(listing));
                        wake();
                    }
                }
            }
            Answer::Message { text, command } => {
                // The message joins what the level's description said.
                let mut said = head.take().unwrap_or_else(|| described.clone());
                said.message = Some((text.clone(), command.clone()));
                match &mut whole {
                    Some((all, kept)) => (*all, *kept) = (NodeList::default(), Some(said)),
                    None => {
                        let _ = tx.send(Msg::Level(LevelBatch { entries: NodeList::default(), head: Some(said) }));
                        let _ = tx.send(Msg::Batch(Listing::default()));
                        wake();
                    }
                }
            }
            Answer::Error(text) => return fail(text.clone()),
            _ => return fail(not_listed()),
        }
        if done {
            break;
        }
    }
    match whole {
        Some((list, kept)) => {
            let Some(listing) = listing_of(&list, path_field, stop) else { return };
            let _ = tx.send(Msg::Level(LevelBatch { entries: list, head: kept.or(head) }));
            send_listing(listing, sorted, tx);
        }
        // A level without entries still shows what its description says.
        None if head.is_some() => {
            let _ = tx.send(Msg::Level(LevelBatch { entries: NodeList::default(), head }));
            let _ = tx.send(Msg::Batch(Listing::default()));
        }
        None => {}
    }
    let _ = tx.send(Msg::Done(Ok(())));
}
