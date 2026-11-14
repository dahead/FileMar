//! Reading a plugin's virtual folder on the loader's worker thread. A level of a virtual file system (API 0.9) is
//! read through a shared read ([`crate::plugins::vfs::reads`]): its batches stream into the list as they come. The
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
use filemar_plugin_host::client::{EntryList, EntryParts, ProvideRequest, Provided, ReadMsg};
use std::collections::HashSet;
use std::hash::{BuildHasher, RandomState};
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

/// Ids seen in one read, to refuse an answer that names an id twice (two independent 64-bit hashes of each).
struct Ids(HashSet<(u64, u64)>, RandomState, RandomState);

impl Ids {
    fn new() -> Ids {
        Ids(HashSet::new(), RandomState::new(), RandomState::new())
    }

    /// The first id of `list` seen before.
    fn twice<'a>(&mut self, list: &'a EntryList) -> Option<&'a str> {
        self.0.reserve(list.len());
        (0..list.len()).map(|i| list.id(i)).find(|id| !self.0.insert((self.1.hash_one(id), self.2.hash_one(id))))
    }
}

/// API 0.9: reads a level, streaming its batches; a reload collects them and sends them sorted.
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
    let read = crate::plugins::vfs::reads::read(&client, parts.plugin, path, request);
    let (mut ids, mut first) = (Ids::new(), true);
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
            ReadMsg::Answer(Some(Provided::Pending)) => continue,
            ReadMsg::Answer(Some(data)) => (data, true),
            ReadMsg::Answer(None) => return fail(not_listed()),
            ReadMsg::Batch { data, done } => (data, *done),
        };
        match data {
            Provided::Entries(e) => {
                if let Some(id) = ids.twice(&e.list) {
                    return fail(filemar_core::tf!("The plugin “{}” listed the entry “{}” twice.", parts.plugin, id));
                }
                let head = first.then(|| LevelHead {
                    status: e.status.clone(),
                    selected: e.selected.clone(),
                    address: e.address.clone(),
                    title: e.title.clone(),
                    columns: e.columns.clone(),
                    message: None,
                });
                if let Some(head) = &head {
                    crate::plugins::vfs::titles::set(path, &head.title, &head.address);
                }
                first = false;
                match &mut whole {
                    Some((list, kept)) => {
                        list.append(e.list.clone());
                        if head.is_some() {
                            *kept = head;
                        }
                    }
                    None => {
                        let Some(listing) = listing_of(&e.list, stop) else { return };
                        let _ = tx.send(Msg::Level(LevelBatch { entries: e.list.clone(), head }));
                        let _ = tx.send(Msg::Batch(listing));
                        wake();
                    }
                }
            }
            Provided::Message { text, command } => {
                let head = LevelHead { message: Some((text.clone(), command.clone())), ..LevelHead::default() };
                match &mut whole {
                    Some((list, kept)) => (*list, *kept) = (EntryList::default(), Some(head)),
                    None => {
                        let _ = tx.send(Msg::Level(LevelBatch { entries: EntryList::default(), head: Some(head) }));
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
    if let Some((list, head)) = whole {
        let Some(listing) = listing_of(&list, stop) else { return };
        let _ = tx.send(Msg::Level(LevelBatch { entries: list, head }));
        send_listing(listing, sorted, tx);
    }
    let _ = tx.send(Msg::Done(Ok(())));
}
