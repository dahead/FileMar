//! Reads a folder on a worker thread. A first load streams the items in batches (a small first batch so the first
//! rows appear within milliseconds, then large batches). A reload of a shown folder (refresh, watcher, cached
//! folder) collects everything and sorts it on the worker, so the UI thread only swaps the result in.
//! Dropping the [`Loader`] cancels the read: the folder reader stops at its next chunk of entries.

use filemar_core::cloud::server::NEEDS_HOST;
use filemar_core::dir_reader::DirReader;
use filemar_core::i18n::t;
use filemar_core::listing::sort::{self, FolderPlacement, SortOrder};
use filemar_core::listing::{ATTR_DIRECTORY, Listing};
use filemar_core::listing::{ItemIx, ItemVec};
use filemar_core::place::{LocalPath, Place, PlaceKind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// Wakes the UI when messages are waiting (called from the worker thread).
pub type Wake = Arc<dyn Fn() + Send + Sync>;

const FIRST_BATCH: usize = 512;
const BATCH: usize = 16 * 1024;

/// The order a re-read sorts its items in on the worker: sort order and folder placement.
pub type Sorting = (SortOrder, FolderPlacement);

pub enum Msg {
    Batch(Listing),
    /// A reload finished: the whole listing with its order (sorted by the given order and folder placement).
    Complete {
        listing: Listing,
        order: Vec<ItemIx>,
        sort: SortOrder,
        folders: FolderPlacement,
    },
    /// Display names of the items of a virtual folder by item name (drive labels in This PC).
    Labels(Vec<(String, String)>),
    /// The items of the trash, by item index (sent before their listing).
    Trash(ItemVec<filemar_platform::TrashEntry>),
    /// The real paths of a tag view's or compare view's items, by item index (sent before their listing).
    Tagged(ItemVec<LocalPath>),
    /// The result a compare view shows and the result as it stands now, whose files are the items (sent before
    /// its listing).
    Compared(crate::compared::SharedResult, Arc<crate::compared::Shown>),
    /// The folder is on a server that needs the user (a password, a host key to accept); `Done` follows.
    NeedsLogin,
    /// The read finished; `Err` holds a message for the user.
    Done(Result<(), String>),
}

pub struct Loader {
    rx: Receiver<Msg>,
    cancel: Arc<AtomicBool>,
    /// A re-read's [`Msg::Tagged`] paths, held until its listing replaces the items on screen.
    held_paths: Option<ItemVec<LocalPath>>,
    /// A re-read's [`Msg::Trash`] entries, held like [`Self::held_paths`].
    held_trash: Option<ItemVec<filemar_platform::TrashEntry>>,
    /// A re-read's [`Msg::Compared`] result, held like [`Self::held_paths`]: its indices are the new listing's.
    held_compared: Option<(crate::compared::SharedResult, Arc<crate::compared::Shown>)>,
}

impl Loader {
    /// Starts reading `place`. With `sorted`, the result arrives as one [`Msg::Complete`] instead of batches.
    pub fn start(place: Place, reader: Arc<dyn DirReader>, wake: Wake, sorted: Option<Sorting>) -> Loader {
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let spawned = std::thread::Builder::new().name("list-folder".into()).spawn(move || {
            let place = match crate::archive::looks_archived(place.path()) {
                true => {
                    // The disk tells archives from folders named like them: the kind is parsed again after that.
                    crate::archive::learn(place.path());
                    place.reparse(&crate::archive::LearnedFolders)
                }
                false => place,
            };
            let folder = place.path();
            // An archive whose file cannot be found is read like a folder (which fails and says why).
            let zip = match place.kind() {
                PlaceKind::Archive { .. } => crate::archive::resolve_nested(folder)
                    .ok()
                    .and_then(|real| filemar_core::archive::split_archive_path(&real)),
                _ => None,
            };
            let streamed = sorted.is_none();
            let mut batch = Listing::with_capacity(FIRST_BATCH);
            let mut limit = FIRST_BATCH;
            let mut visit = |name: &std::ffi::OsStr, meta: filemar_core::listing::ItemMeta| {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                if meta.attrs & ATTR_DIRECTORY != 0 {
                    // A folder named like an archive (`backup.zip/`) is no archive.
                    crate::archive::note_folder(folder, name);
                }
                batch.push_os(name, meta);
                if streamed && batch.len() >= limit {
                    limit = BATCH;
                    let full = std::mem::replace(&mut batch, Listing::with_capacity(BATCH));
                    if tx.send(Msg::Batch(full)).is_ok() {
                        wake();
                    }
                }
            };
            let result = match place.kind() {
                _ if let Some((archive, inner)) = &zip => {
                    read_zip(archive, inner, sorted, &tx, &stop);
                    return wake();
                }
                PlaceKind::Trash => {
                    read_trash(sorted, &tx);
                    return wake();
                }
                PlaceKind::Tag => {
                    read_tagged(place.tag_name().unwrap_or_default(), sorted, &tx);
                    return wake();
                }
                PlaceKind::Compare(id) => {
                    read_compared(*id, sorted, &tx);
                    return wake();
                }
                PlaceKind::ThisPc => {
                    let mut labels = Vec::new();
                    let mut label = |name: &std::ffi::OsStr, text: &str| {
                        labels.push((name.to_string_lossy().into_owned(), text.to_owned()));
                    };
                    let result = reader.read_dir_labeled(folder, &mut visit, &mut label);
                    let _ = tx.send(Msg::Labels(labels));
                    result
                }
                PlaceKind::Remote(remote) => read_remote(remote, &mut visit, &stop),
                PlaceKind::BadRemote => Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, t(NEEDS_HOST))),
                // A local folder or a share list (the platform's reader lists the shares). Leaving the folder stops
                // the read itself (no `statx` for the rest of a slow folder).
                _ => reader.read_dir_until(folder, &mut visit, &|| stop.load(Ordering::Relaxed)),
            };
            if stop.load(Ordering::Relaxed) {
                return;
            }
            match sorted {
                Some((order_by, folders)) if result.is_ok() => {
                    let mut order: Vec<ItemIx> = batch.ixs().collect();
                    sort::sort_indices(&batch, &mut order, order_by, folders);
                    let _ = tx.send(Msg::Complete { listing: batch, order, sort: order_by, folders });
                }
                _ if !batch.is_empty() => {
                    let _ = tx.send(Msg::Batch(batch));
                }
                _ => {}
            }
            if result.as_ref().is_err_and(|e| filemar_remote::problem(e).is_some()) {
                let _ = tx.send(Msg::NeedsLogin);
            }
            let _ = tx.send(Msg::Done(result.map_err(|e| describe(&e))));
            wake();
        });
        if let Err(e) = spawned {
            let (tx, rx2) = channel();
            let _ = tx.send(Msg::Done(Err(filemar_core::tf!("list.cannot_start_reading_folder", e))));
            return Loader { rx: rx2, cancel, held_paths: None, held_trash: None, held_compared: None };
        }
        Loader { rx, cancel, held_paths: None, held_trash: None, held_compared: None }
    }

    /// Holds a re-read's paths until its listing arrives ([`Self::take_paths`]).
    pub fn hold_paths(&mut self, paths: ItemVec<LocalPath>) {
        self.held_paths = Some(paths);
    }

    pub fn take_paths(&mut self) -> Option<ItemVec<LocalPath>> {
        self.held_paths.take()
    }

    /// Holds a re-read's trash entries until its listing arrives ([`Self::take_trash`]).
    pub fn hold_trash(&mut self, entries: ItemVec<filemar_platform::TrashEntry>) {
        self.held_trash = Some(entries);
    }

    pub fn take_trash(&mut self) -> Option<ItemVec<filemar_platform::TrashEntry>> {
        self.held_trash.take()
    }

    /// Holds a re-read's compare result until its listing arrives ([`Self::take_compared`]).
    pub fn hold_compared(&mut self, result: crate::compared::SharedResult, shown: Arc<crate::compared::Shown>) {
        self.held_compared = Some((result, shown));
    }

    pub fn take_compared(&mut self) -> Option<(crate::compared::SharedResult, Arc<crate::compared::Shown>)> {
        self.held_compared.take()
    }

    /// The next message, `None` if nothing is waiting.
    pub fn poll(&self) -> Option<Msg> {
        match self.rx.try_recv() {
            Ok(msg) => Some(msg),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                Some(Msg::Done(Err(t("list.reading_folder_stopped_unexpectedly").into())))
            }
        }
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// Lists a folder inside an archive (the index is cached per archive; no streaming).
fn read_zip(
    archive: &std::path::Path,
    inner: &str,
    sorted: Option<Sorting>,
    tx: &std::sync::mpsc::Sender<Msg>,
    stop: &AtomicBool,
) {
    // A compressed tar is read to its end for its list: leaving the folder meanwhile stops that.
    let stopped = || stop.load(Ordering::Relaxed);
    let result =
        filemar_core::archive::ArchiveIndex::open_cached(archive, &stopped).and_then(|index| index.listing(inner));
    match result {
        Ok(listing) => {
            match sorted {
                Some((order_by, folders)) => {
                    let mut order: Vec<ItemIx> = listing.ixs().collect();
                    sort::sort_indices(&listing, &mut order, order_by, folders);
                    let _ = tx.send(Msg::Complete { listing, order, sort: order_by, folders });
                }
                None if !listing.is_empty() => {
                    let _ = tx.send(Msg::Batch(listing));
                }
                None => {}
            }
            let _ = tx.send(Msg::Done(Ok(())));
        }
        Err(e) => {
            let _ = tx.send(Msg::Done(Err(filemar_core::tf!("list.archive_cannot_read", e))));
        }
    }
}

/// Lists the trash: items named as they were, dated when they were deleted (the "Date deleted" column).
fn read_trash(sorted: Option<Sorting>, tx: &std::sync::mpsc::Sender<Msg>) {
    let entries = match filemar_platform::current().trash_items() {
        Ok(entries) => entries,
        Err(e) => {
            let _ = tx.send(Msg::Done(Err(filemar_core::tf!("list.trash_cannot_read", e))));
            return;
        }
    };
    let mut listing = Listing::with_capacity(entries.len());
    for e in &entries {
        let attrs = if e.is_dir { filemar_core::listing::ATTR_DIRECTORY } else { 0 };
        let meta = filemar_core::listing::ItemMeta { attrs, size: e.size, modified: e.deleted, ..Default::default() };
        listing.push_os(&e.name, meta);
    }
    // Pushed in the entries' order: entry `k` is item `k`.
    let _ = tx.send(Msg::Trash(ItemVec::from_vec(entries)));
    match sorted {
        Some((order_by, folders)) => {
            let mut order: Vec<ItemIx> = listing.ixs().collect();
            sort::sort_indices(&listing, &mut order, order_by, folders);
            let _ = tx.send(Msg::Complete { listing, order, sort: order_by, folders });
        }
        None if !listing.is_empty() => {
            let _ = tx.send(Msg::Batch(listing));
        }
        None => {}
    }
    let _ = tx.send(Msg::Done(Ok(())));
}

/// Lists the items carrying `tag`: the index names them, each one is checked against its file (gone, or without
/// the tag any more: the index learns it and the item is left out).
fn read_tagged(tag: &str, sorted: Option<Sorting>, tx: &std::sync::mpsc::Sender<Msg>) {
    use crate::tag_index::{self, Msg as IndexMsg};
    let store = filemar_platform::current().tags();
    let found = tag_index::items_with(tag);
    let mut listing = Listing::with_capacity(found.len());
    let mut paths = ItemVec::with_capacity(found.len());
    for (path, _) in found {
        let (meta, value) = match (std::fs::symlink_metadata(&path), store.read(&path)) {
            (Ok(meta), Ok(value)) => (meta, value),
            (Err(e), _) if e.kind() == std::io::ErrorKind::NotFound => {
                tag_index::forget(path);
                continue;
            }
            _ => continue,
        };
        if !value.as_deref().is_some_and(|v| filemar_core::tags::has(v, tag)) {
            tag_index::send_from_worker(IndexMsg::Set(path, value));
            continue;
        }
        let Some(name) = path.file_name() else { continue };
        listing.push_os(name, filemar_core::dir_reader::meta_from_std(&meta));
        // The tag index names files on this computer (the tags are stored with them).
        paths.push(LocalPath::from_system(path));
    }
    let _ = tx.send(Msg::Tagged(paths));
    match sorted {
        Some((order_by, folders)) => {
            let mut order: Vec<ItemIx> = listing.ixs().collect();
            sort::sort_indices(&listing, &mut order, order_by, folders);
            let _ = tx.send(Msg::Complete { listing, order, sort: order_by, folders });
        }
        None if !listing.is_empty() => {
            let _ = tx.send(Msg::Batch(listing));
        }
        None => {}
    }
    let _ = tx.send(Msg::Done(Ok(())));
}

/// Lists the files of the result of compare job `id` as it stands now (core `compare_files::current`: files that
/// are gone and groups left with one file leave it): item `i` is file `i` of that result.
fn read_compared(id: u64, sorted: Option<Sorting>, tx: &std::sync::mpsc::Sender<Msg>) {
    use filemar_core::compare_files::Presence;
    let Some(result) = crate::compared::get(id).filter(|r| r.get().is_some()) else {
        let _ = tx.send(Msg::Done(Err(t("compare.result_gone").to_owned())));
        return;
    };
    let Some(compared) = result.get() else { return };
    let files = filemar_platform::current().files();
    let mut metas = Vec::with_capacity(compared.files.len());
    let presence: Vec<Presence> = compared
        .files
        .iter()
        .map(|file| match std::fs::symlink_metadata(&file.path) {
            Ok(meta) if meta.is_file() => {
                metas.push(Some(filemar_core::dir_reader::meta_from_std(&meta)));
                Presence::Here(files.identity(&file.path))
            }
            // Gone, or no longer a file.
            _ => {
                metas.push(None);
                Presence::Gone
            }
        })
        .collect();
    let (now, origin) = filemar_core::compare_files::current(compared, &presence);
    let mut listing = Listing::with_capacity(now.files.len());
    let mut paths = ItemVec::with_capacity(now.files.len());
    for (file, &i) in now.files.iter().zip(&origin) {
        let meta =
            metas[i as usize].unwrap_or(filemar_core::listing::ItemMeta { size: file.size, ..Default::default() });
        let name = file.path.file_name().unwrap_or(file.path.as_os_str());
        listing.push_os(name, meta);
        // A compare job compares files on this computer.
        paths.push(LocalPath::from_system(file.path.clone()));
    }
    let _ = tx.send(Msg::Tagged(paths));
    // One item per file of `now`, in its order: file `k` is item `k`.
    let origin = ItemVec::from_vec(origin);
    let _ = tx.send(Msg::Compared(result.clone(), Arc::new(crate::compared::Shown { result: now, origin })));
    match sorted {
        Some((order_by, folders)) => {
            let mut order: Vec<ItemIx> = listing.ixs().collect();
            sort::sort_indices(&listing, &mut order, order_by, folders);
            let _ = tx.send(Msg::Complete { listing, order, sort: order_by, folders });
        }
        None if !listing.is_empty() => {
            let _ = tx.send(Msg::Batch(listing));
        }
        None => {}
    }
    let _ = tx.send(Msg::Done(Ok(())));
}

/// A user-facing message for a failed folder read: what happened, in plain words.
/// Lists a folder on a server (connected through the shared connection; a login the user must give fails).
fn read_remote(
    remote: &filemar_core::remote::RemotePath,
    visit: &mut dyn FnMut(&std::ffi::OsStr, filemar_core::listing::ItemMeta),
    stop: &AtomicBool,
) -> std::io::Result<()> {
    use filemar_core::remote::RemoteHub as _;
    let fs = filemar_remote::hub().connect(&remote.server)?;
    fs.list(&remote.path, &mut |name, meta| visit(std::ffi::OsStr::new(name), meta), &|| stop.load(Ordering::Relaxed))
}

fn describe(e: &std::io::Error) -> String {
    if filemar_remote::problem(e).is_some() {
        return e.to_string();
    }
    match e.kind() {
        std::io::ErrorKind::NotFound => t("list.folder_does_not_exist").into(),
        std::io::ErrorKind::PermissionDenied => t("list.do_not_have_permission").into(),
        _ => filemar_core::tf!("list.folder_cannot_read", e),
    }
}
