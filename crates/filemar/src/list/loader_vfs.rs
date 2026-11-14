//! Reading a plugin's virtual folder on the loader's worker thread. A level of a virtual file system (API 0.9) is
//! described once per visit (`PROVIDE_LEVEL`: title, address, status, profile, entries to select) and read through
//! a shared job ([`crate::plugins::vfs::jobs`]): its batches stream into the list as they come. The
//! path lists of API 0.4–0.8 become entries with real paths, their metadata read here. An entry with a real path
//! and no size or times from the plugin gets them from the disk.

use super::level::{LevelBatch, LevelHead};
use super::loader::Msg;
use filemar_core::listing::sort::{self, SortOrder};
use filemar_core::listing::{
    ATTR_DIRECTORY, ATTR_HIDDEN, ATTR_LINK, ItemMeta, Listing, MISSING_CREATED, MISSING_MODIFIED, MISSING_SIZE,
};
use filemar_core::virtual_folder;
use filemar_plugin_api::abi::{
    ENTRY_FOLDER, ENTRY_HAS_CREATED, ENTRY_HAS_MODIFIED, ENTRY_HAS_SIZE, ENTRY_HIDDEN, ENTRY_LINK, PROVIDER_FOLDER,
};
use filemar_plugin_host::client::{EntryList, EntryParts, JobMsg, ProvideRequest, Provided};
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
    sorted: Option<SortOrder>,
    tx: &Sender<Msg>,
    stop: &AtomicBool,
    wake: &super::loader::Wake,
) {
    if virtual_folder::vfs_level(folder).is_some() {
        read_level(folder, reason, sorted, tx, stop, wake);
    } else {
        read_paths(folder, reason, sorted, tx, stop);
    }
}

/// The metadata of an entry: the plugin's, else (with a real path and none of it) the disk's.
fn meta_of(list: &EntryList, i: usize) -> ItemMeta {
    let flags = u32::from(list.flags(i));
    let real = list.real_path(i);
    let has_any = flags & (ENTRY_HAS_SIZE | ENTRY_HAS_MODIFIED | ENTRY_HAS_CREATED) != 0;
    if !real.is_empty()
        && !has_any
        && let Some(meta) = disk_meta(Path::new(real))
    {
        return meta;
    }
    plugin_meta(list, i)
}

/// The metadata of an entry as the plugin gave it (no disk access: callable on the UI thread).
pub(super) fn plugin_meta(list: &EntryList, i: usize) -> ItemMeta {
    let e = &list.entries[i];
    let flags = u32::from(list.flags(i));
    let (size, modified, created) = list.meta(i);
    let kind = u32::from(e.kind);
    let mut attrs = if kind == ENTRY_FOLDER { ATTR_DIRECTORY } else { 0 };
    if kind == ENTRY_LINK {
        attrs |= ATTR_LINK;
    }
    if flags & ENTRY_HIDDEN != 0 {
        attrs |= ATTR_HIDDEN;
    }
    let missing = |flag: u32, bit: u8| if flags & flag == 0 { bit } else { 0 };
    ItemMeta {
        attrs,
        size,
        modified,
        created,
        missing: missing(ENTRY_HAS_SIZE, MISSING_SIZE)
            | missing(ENTRY_HAS_MODIFIED, MISSING_MODIFIED)
            | missing(ENTRY_HAS_CREATED, MISSING_CREATED),
        ..ItemMeta::default()
    }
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

/// The listing of `list`'s entries (labels as names), in its order.
fn listing_of(list: &EntryList, stop: &AtomicBool) -> Option<Listing> {
    let mut listing = Listing::with_capacity(list.len());
    for i in 0..list.len() {
        if i % 1024 == 0 && stop.load(Ordering::Relaxed) {
            return None;
        }
        listing.push_str(list.label(i), meta_of(list, i));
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

/// API 0.4–0.8: the plugin names full paths; those that exist become entries with real paths.
fn read_paths(folder: &Path, reason: u32, sorted: Option<SortOrder>, tx: &Sender<Msg>, stop: &AtomicBool) {
    let listed = match crate::plugins::virtual_folders::list(folder, reason) {
        Ok(listed) => listed,
        Err(e) => {
            let _ = tx.send(Msg::Done(Err(e)));
            return;
        }
    };
    let mut entries = EntryList::default();
    entries.reserve_exact(listed.paths.len(), listed.paths.iter().map(String::len).sum());
    let mut listing = Listing::with_capacity(listed.paths.len());
    for path in &listed.paths {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let p = Path::new(path);
        let (Some(name), Some(meta)) = (p.file_name(), disk_meta(p)) else { continue };
        let label = name.to_string_lossy();
        let kind = if meta.attrs & ATTR_DIRECTORY != 0 { ENTRY_FOLDER as u8 } else { 0 };
        entries.push(EntryParts { id: path, label: &label, real_path: path, kind, ..EntryParts::default() }, []);
        listing.push_os(name, meta);
    }
    entries.shrink_to_fit();
    let head = LevelHead { status: listed.status, selected: listed.selected, ..LevelHead::default() };
    let _ = tx.send(Msg::Level(LevelBatch { entries, head: Some(head) }));
    send_listing(listing, sorted, tx);
    let _ = tx.send(Msg::Done(Ok(())));
}

/// Entries seen in one read, to refuse an answer that names one twice (two independent 64-bit hashes of each
/// chain and id).
struct Ids(HashSet<(u64, u64)>, RandomState, RandomState);

impl Ids {
    fn new() -> Ids {
        Ids(HashSet::new(), RandomState::new(), RandomState::new())
    }

    /// The id of the first entry of `list` seen before.
    fn twice<'a>(&mut self, list: &'a EntryList) -> Option<&'a str> {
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

/// The head of the level `folder`: its description – asked from the plugin on a visit (`first`) or when none is
/// known, else as last answered – and the columns of its profile. `Err`: the message for the user (empty: the list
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
    let columns = profiles::of_level_named(folder, &described.profile).map(|p| p.columns.clone()).unwrap_or_default();
    Ok(LevelHead { status: described.status, selected, columns, message: None })
}

/// API 0.9: describes and reads a level, streaming its batches; a reload collects them and sends them sorted.
fn read_level(
    folder: &Path,
    reason: u32,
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
    let request = ProvideRequest {
        provider: parts.folder.to_owned(),
        kind: PROVIDER_FOLDER,
        path: path.to_owned(),
        segments: filemar_core::chain::segment_list(parts.argument),
        reason,
        ..ProvideRequest::default()
    };
    // Both requests go out at once; the description is short and comes first.
    let read = crate::plugins::vfs::jobs::read(&client, parts.plugin, path, request);
    let mut head = match head_of(folder, path, reason == filemar_plugin_api::abi::PROVIDE_FIRST, stop) {
        Ok(head) => Some(head),
        Err(text) if text.is_empty() => return,
        Err(text) => return fail(text),
    };
    let described = head.clone().map(|h| LevelHead { selected: Vec::new(), ..h }).unwrap_or_default();
    let mut ids = Ids::new();
    // A reload sends everything at once, sorted.
    let mut whole = sorted.map(|_| (EntryList::default(), None::<LevelHead>));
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
            JobMsg::Answer(Some(Provided::Pending)) => continue,
            JobMsg::Progress(progress) => {
                let _ = tx.send(Msg::Progress(progress.clone()));
                wake();
                continue;
            }
            JobMsg::Answer(Some(data)) => (data, true),
            JobMsg::Later { data: Some(data), done } => (data, *done),
            JobMsg::Answer(None) | JobMsg::Later { data: None, .. } => return fail(not_listed()),
        };
        match data {
            Provided::Entries(list) => {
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
                        let Some(listing) = listing_of(list, stop) else { return };
                        let _ = tx.send(Msg::Level(LevelBatch { entries: (**list).clone(), head: head.take() }));
                        let _ = tx.send(Msg::Batch(listing));
                        wake();
                    }
                }
            }
            Provided::Message { text, command } => {
                // The message joins what the level's description said.
                let mut said = head.take().unwrap_or_else(|| described.clone());
                said.message = Some((text.clone(), command.clone()));
                match &mut whole {
                    Some((all, kept)) => (*all, *kept) = (EntryList::default(), Some(said)),
                    None => {
                        let _ = tx.send(Msg::Level(LevelBatch { entries: EntryList::default(), head: Some(said) }));
                        let _ = tx.send(Msg::Batch(Listing::default()));
                        wake();
                    }
                }
            }
            Provided::Error(text) => return fail(text.clone()),
            _ => return fail(not_listed()),
        }
        if done {
            break;
        }
    }
    match whole {
        Some((list, kept)) => {
            let Some(listing) = listing_of(&list, stop) else { return };
            let _ = tx.send(Msg::Level(LevelBatch { entries: list, head: kept.or(head) }));
            send_listing(listing, sorted, tx);
        }
        // A level without entries still shows what its description says.
        None if head.is_some() => {
            let _ = tx.send(Msg::Level(LevelBatch { entries: EntryList::default(), head }));
            let _ = tx.send(Msg::Batch(Listing::default()));
        }
        None => {}
    }
    let _ = tx.send(Msg::Done(Ok(())));
}
