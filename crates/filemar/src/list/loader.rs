//! Reads a folder on a worker thread. A first load streams the items in batches (a small first batch so the first
//! rows appear within milliseconds, then large batches). A reload of a shown folder (refresh, watcher, cached
//! folder) collects everything and sorts it on the worker, so the UI thread only swaps the result in.
//! Dropping the [`Loader`] cancels the read: the folder reader stops at its next chunk of entries.

use filemar_core::dir_reader::DirReader;
use filemar_core::i18n::t;
use filemar_core::listing::sort::{self, SortOrder};
use filemar_core::listing::{ATTR_DIRECTORY, Listing};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// Wakes the UI when messages are waiting (called from the worker thread).
pub type Wake = Arc<dyn Fn() + Send + Sync>;

const FIRST_BATCH: usize = 512;
const BATCH: usize = 16 * 1024;

pub enum Msg {
    Batch(Listing),
    /// A reload finished: the whole listing with its order (sorted by the given order).
    Complete {
        listing: Listing,
        order: Vec<u32>,
        sort: SortOrder,
    },
    /// Display names of the items of a virtual folder by item name (drive labels in This PC).
    Labels(Vec<(String, String)>),
    /// The items of the trash, by item index (sent before their listing).
    Trash(Vec<filemar_platform::TrashEntry>),
    /// A plugin's virtual folder (sent before its listing).
    Real(PluginListed),
    /// The read finished; `Err` holds a message for the user.
    Done(Result<(), String>),
}

/// What a plugin's virtual folder lists: the items' real paths by item index, the plugin's status bar text and the
/// paths it wants selected.
pub struct PluginListed {
    pub real: Vec<PathBuf>,
    pub status: String,
    pub selected: Vec<String>,
}

pub struct Loader {
    rx: Receiver<Msg>,
    cancel: Arc<AtomicBool>,
}

impl Loader {
    /// Starts reading `folder`. With `sorted`, the result arrives as one [`Msg::Complete`] instead of batches.
    /// `reason` is what a plugin's virtual folder is asked with (`PROVIDE_FIRST` / `PROVIDE_REFRESH`).
    pub fn start(
        folder: PathBuf,
        reader: Arc<dyn DirReader>,
        wake: Wake,
        sorted: Option<SortOrder>,
        reason: u32,
    ) -> Loader {
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let spawned = std::thread::Builder::new().name("list-folder".into()).spawn(move || {
            if crate::archive::looks_archived(&folder) {
                crate::archive::learn(&folder);
            }
            if crate::archive::in_archive(&folder)
                && let Some((archive, inner)) = crate::archive::resolve_nested(&folder)
                    .ok()
                    .and_then(|real| filemar_core::archive::split_archive_path(&real))
            {
                read_zip(&archive, &inner, sorted, &tx, &stop);
                wake();
                return;
            }
            if filemar_core::virtual_folder::is_trash(&folder) {
                read_trash(sorted, &tx);
                wake();
                return;
            }
            if filemar_core::virtual_folder::plugin_folder(&folder).is_some() {
                read_plugin(&folder, reason, sorted, &tx, &stop);
                wake();
                return;
            }
            let streamed = sorted.is_none();
            let mut batch = Listing::with_capacity(FIRST_BATCH);
            let mut limit = FIRST_BATCH;
            let mut visit = |name: &std::ffi::OsStr, meta: filemar_core::listing::ItemMeta| {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                if meta.attrs & ATTR_DIRECTORY != 0 {
                    // A folder named like an archive (`backup.zip/`) is no archive.
                    crate::archive::note_folder(&folder, name);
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
            let result = if filemar_core::virtual_folder::is_this_pc(&folder) {
                let mut labels = Vec::new();
                let mut label = |name: &std::ffi::OsStr, text: &str| {
                    labels.push((name.to_string_lossy().into_owned(), text.to_owned()));
                };
                let result = reader.read_dir_labeled(&folder, &mut visit, &mut label);
                let _ = tx.send(Msg::Labels(labels));
                result
            } else {
                // Leaving the folder stops the read itself (no `statx` for the rest of a slow folder).
                reader.read_dir_until(&folder, &mut visit, &|| stop.load(Ordering::Relaxed))
            };
            if stop.load(Ordering::Relaxed) {
                return;
            }
            match sorted {
                Some(order_by) if result.is_ok() => {
                    let mut order: Vec<u32> = (0..batch.len() as u32).collect();
                    sort::sort_indices(&batch, &mut order, order_by);
                    let _ = tx.send(Msg::Complete { listing: batch, order, sort: order_by });
                }
                _ if !batch.is_empty() => {
                    let _ = tx.send(Msg::Batch(batch));
                }
                _ => {}
            }
            let _ = tx.send(Msg::Done(result.map_err(|e| describe(&e))));
            wake();
        });
        if let Err(e) = spawned {
            let (tx, rx2) = channel();
            let _ = tx.send(Msg::Done(Err(filemar_core::tf!("Cannot start reading the folder: {}", e))));
            return Loader { rx: rx2, cancel };
        }
        Loader { rx, cancel }
    }

    /// The next message, `None` if nothing is waiting.
    pub fn poll(&self) -> Option<Msg> {
        match self.rx.try_recv() {
            Ok(msg) => Some(msg),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                Some(Msg::Done(Err(t("Reading the folder stopped unexpectedly").into())))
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
    sorted: Option<SortOrder>,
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
                Some(order_by) => {
                    let mut order: Vec<u32> = (0..listing.len() as u32).collect();
                    sort::sort_indices(&listing, &mut order, order_by);
                    let _ = tx.send(Msg::Complete { listing, order, sort: order_by });
                }
                None if !listing.is_empty() => {
                    let _ = tx.send(Msg::Batch(listing));
                }
                None => {}
            }
            let _ = tx.send(Msg::Done(Ok(())));
        }
        Err(e) => {
            let _ = tx.send(Msg::Done(Err(filemar_core::tf!("The archive cannot be read: {}", e))));
        }
    }
}

/// Lists the trash: items named as they were, dated when they were deleted (the "Date deleted" column).
fn read_trash(sorted: Option<SortOrder>, tx: &std::sync::mpsc::Sender<Msg>) {
    let entries = match filemar_platform::current().trash_items() {
        Ok(entries) => entries,
        Err(e) => {
            let _ = tx.send(Msg::Done(Err(filemar_core::tf!("The trash cannot be read: {}", e))));
            return;
        }
    };
    let mut listing = Listing::with_capacity(entries.len());
    for e in &entries {
        let attrs = if e.is_dir { filemar_core::listing::ATTR_DIRECTORY } else { 0 };
        let meta = filemar_core::listing::ItemMeta { attrs, size: e.size, modified: e.deleted, ..Default::default() };
        listing.push_os(&e.name, meta);
    }
    let _ = tx.send(Msg::Trash(entries));
    send_whole(listing, sorted, tx);
}

/// Sends a listing read at once: sorted as one message, else as one batch; then the end of the read.
fn send_whole(listing: Listing, sorted: Option<SortOrder>, tx: &std::sync::mpsc::Sender<Msg>) {
    match sorted {
        Some(order_by) => {
            let mut order: Vec<u32> = (0..listing.len() as u32).collect();
            sort::sort_indices(&listing, &mut order, order_by);
            let _ = tx.send(Msg::Complete { listing, order, sort: order_by });
        }
        None if !listing.is_empty() => {
            let _ = tx.send(Msg::Batch(listing));
        }
        None => {}
    }
    let _ = tx.send(Msg::Done(Ok(())));
}

/// Lists a plugin's virtual folder: the plugin names the items' paths (asked on this thread), their metadata is read
/// here; paths that do not exist (any more) are left out.
fn read_plugin(
    folder: &std::path::Path,
    reason: u32,
    sorted: Option<SortOrder>,
    tx: &std::sync::mpsc::Sender<Msg>,
    stop: &AtomicBool,
) {
    let crate::plugins::virtual_folders::Listed { paths, status, selected } =
        match crate::plugins::virtual_folders::list(folder, reason) {
            Ok(listed) => listed,
            Err(e) => {
                let _ = tx.send(Msg::Done(Err(e)));
                return;
            }
        };
    let mut listing = Listing::with_capacity(paths.len());
    let mut real = Vec::with_capacity(paths.len());
    for path in paths.into_iter().map(PathBuf::from) {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let (Some(name), Ok(meta)) = (path.file_name(), std::fs::symlink_metadata(&path)) else { continue };
        let mut item = filemar_core::dir_reader::meta_from_std(&meta);
        if meta.is_symlink() {
            item.attrs |= filemar_core::listing::ATTR_LINK;
            if path.is_dir() {
                item.attrs |= filemar_core::listing::ATTR_DIRECTORY;
            }
        }
        listing.push_os(name, item);
        real.push(path);
    }
    let _ = tx.send(Msg::Real(PluginListed { real, status, selected }));
    send_whole(listing, sorted, tx);
}

/// A user-facing message for a failed folder read: what happened, in plain words.
fn describe(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => t("This folder does not exist (any more).").into(),
        std::io::ErrorKind::PermissionDenied => t("You do not have permission to open this folder.").into(),
        _ => filemar_core::tf!("The folder cannot be read: {}", e),
    }
}
