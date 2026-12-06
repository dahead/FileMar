//! Reads a folder on a worker thread. A first load streams the items in batches (a small first batch so the first
//! rows appear within milliseconds, then large batches). A reload of a shown folder (refresh, watcher, cached
//! folder) collects everything and sorts it on the worker, so the UI thread only swaps the result in.
//! Dropping the [`Loader`] cancels the read: the folder reader stops at its next chunk of entries.

use crate::list::annotations::ReadNote;
use filemar_core::settings::LearnedFolders;
use filemar_fs::control::Control;
use filemar_fs::listing::DirReader;
use filemar_fs::listing::{self, FolderPlacement, SortOrder};
use filemar_fs::listing::{ItemIx, ItemVec};
use filemar_fs::listing::{ItemKind, Listing};
use filemar_fs::path::{LocalPath, Place};
use filemar_fs::server::{ConnectError, ConnectProblem};
use filemar_fs::tags::TagId;
use filemar_fs::transfer::{IoFailure, JobId};
use filemar_i18n::t;
use filemar_ui_base::worker::LaneJob;
use std::cell::Cell;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

pub(super) use filemar_view::view_link::Wake;

const FIRST_BATCH: usize = 512;
const BATCH: usize = 16 * 1024;

/// The order a re-read sorts its items in on the worker: sort order and folder placement.
pub(super) type Sorting = (SortOrder, FolderPlacement);

pub(crate) enum Msg {
    Batch(Listing),
    /// A reload finished: the whole listing with its order (sorted by the given order and folder placement).
    Complete {
        listing: Listing,
        order: Vec<ItemIx>,
        sort: SortOrder,
        folders: FolderPlacement,
    },
    /// The place read is another kind than it was shown as: a folder named like an archive (`backup.zip`) is a real
    /// folder, or an archive file after all (sent before the listing).
    Settled(Place),
    /// What the read tells the annotations about its items (sent before their listing).
    Note(ReadNote),
    /// The folder is on a server that needs the user (a password, a host key to accept); `Done` follows.
    NeedsLogin,
    /// The read finished; `Err` holds a message for the user.
    Done(Result<(), String>),
}

pub(crate) struct Loader {
    rx: Receiver<Msg>,
    control: Control,
    /// A re-read's [`Msg::Note`]s in arrival order, held until its listing replaces the items on screen (their
    /// indices are the new listing's).
    held: Vec<ReadNote>,
    /// When the read started, whether anything came yet, and how long it may stay silent before its drive counts
    /// as not responding ([`Self::not_responding`]).
    started: Instant,
    heard: Cell<bool>,
    patience: Option<Duration>,
}

impl Loader {
    /// Starts reading `place`: `run` starts the read on its thread (the drive's lane, or a thread of its own). With
    /// `sorted`, the result arrives as one [`Msg::Complete`] instead of batches. `learned` bounds the folders named
    /// like archives the read remembers as real folders.
    pub(crate) fn start(
        place: Place,
        reader: Arc<dyn DirReader>,
        wake: Wake,
        sorted: Option<Sorting>,
        learned: LearnedFolders,
        run: impl FnOnce(LaneJob) -> std::io::Result<()>,
    ) -> Loader {
        let (tx, rx) = channel();
        let control = Control::new();
        let stop = control.clone();
        let spawned = run(Box::new(move || {
            // Gone while it waited for its drive's lane.
            if stop.is_cancelled() {
                return;
            }
            let place = match place.named_like_archive() {
                true => {
                    // The disk tells archives from folders named like them: the place is decided again after that.
                    crate::archive::learn(&place, learned);
                    let settled = crate::archive::settle(place.clone());
                    if settled != place {
                        let _ = tx.send(Msg::Settled(settled.clone()));
                    }
                    settled
                }
                false => place,
            };
            // An archive whose file cannot be found is not read (its folder "does not exist").
            let zip = match &place {
                Place::Archive(at) => crate::archive::resolve_nested(at).ok().filter(|real| real.file.is_file()),
                _ => None,
            };
            let local = place.local_folder();
            let streamed = sorted.is_none();
            let mut batch = Listing::with_capacity(FIRST_BATCH);
            let mut limit = FIRST_BATCH;
            let mut visit = |name: &std::ffi::OsStr, meta: filemar_fs::listing::ItemMeta| {
                if stop.is_cancelled() {
                    return;
                }
                if let Some(folder) = local
                    && meta.kind.is_folder()
                {
                    // A folder named like an archive (`backup.zip/`) is no archive.
                    crate::archive::note_folder(folder, name, learned);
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
            let result = match &place {
                _ if let Some(real) = &zip => {
                    read_zip(&real.file, &real.inner, sorted, &tx, &stop);
                    return wake();
                }
                Place::Trash => {
                    read_trash(sorted, &tx);
                    return wake();
                }
                Place::Tag(tag) => {
                    read_tagged(tag, sorted, &tx);
                    return wake();
                }
                Place::Compare(id) => {
                    read_compared(*id, sorted, &tx);
                    return wake();
                }
                Place::ThisPc => {
                    read_drives(sorted, &tx);
                    return wake();
                }
                Place::Shares(server) => {
                    filemar_platform::current().network().shares(server, &mut visit).map_err(ReadFailure::from)
                }
                Place::Remote(remote) => read_remote(remote, &mut visit, &stop),
                // Leaving the folder stops the read itself (no `statx` for the rest of a slow folder).
                Place::Folder(local) => reader.read_dir_until(local, &mut visit, &stop).map_err(ReadFailure::from),
                // An archive whose file cannot be found; the jobs view and a saved search's results are no folder
                // to read (the search finds the results).
                Place::Archive(_) | Place::Jobs | Place::SavedSearch(_) => {
                    Err(ReadFailure::from(std::io::Error::from(std::io::ErrorKind::NotFound)))
                }
            };
            if stop.is_cancelled() {
                return;
            }
            send_listing(batch, sorted.filter(|_| result.is_ok()), &tx);
            if let Err(ReadFailure::NeedsUser(_)) = &result {
                let _ = tx.send(Msg::NeedsLogin);
            }
            let _ = tx.send(Msg::Done(result.map_err(|e| e.describe())));
            wake();
        }));
        if let Err(e) = spawned {
            let (tx, rx2) = channel();
            let _ = tx.send(Msg::Done(Err(filemar_i18n::tf!("list.cannot_start_reading_folder", e))));
            return Loader::new(rx2, control);
        }
        Loader::new(rx, control)
    }

    fn new(rx: Receiver<Msg>, control: Control) -> Loader {
        Loader { rx, control, held: Vec::new(), started: Instant::now(), heard: Cell::new(false), patience: None }
    }

    /// The read counts as not responding once it stayed silent for `patience`.
    pub(crate) fn set_patience(&mut self, patience: Duration) {
        self.patience = Some(patience);
    }

    /// Nothing came for longer than the patience given: the drive does not answer (a hanging network drive).
    pub(crate) fn not_responding(&self) -> bool {
        !self.heard.get() && self.patience.is_some_and(|p| self.started.elapsed() >= p)
    }

    /// Holds a re-read's note until its listing arrives ([`Self::take_held`]).
    pub(crate) fn hold(&mut self, note: ReadNote) {
        self.held.push(note);
    }

    /// The held notes in the order they came; none are held afterwards.
    pub(crate) fn take_held(&mut self) -> Vec<ReadNote> {
        std::mem::take(&mut self.held)
    }

    /// The next message, `None` if nothing is waiting.
    pub(crate) fn poll(&self) -> Option<Msg> {
        match self.rx.try_recv() {
            Ok(msg) => {
                self.heard.set(true);
                Some(msg)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                Some(Msg::Done(Err(t("list.reading_folder_stopped_unexpectedly").into())))
            }
        }
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        self.control.cancel();
    }
}

/// Lists a folder inside an archive (the index is cached per archive; no streaming).
fn read_zip(
    archive: &std::path::Path,
    inner: &filemar_fs::path::ArchivePath,
    sorted: Option<Sorting>,
    tx: &std::sync::mpsc::Sender<Msg>,
    stop: &Control,
) {
    // A compressed tar is read to its end for its list: leaving the folder meanwhile stops that.
    let result = filemar_fs::archive::open_cached(archive, stop).and_then(|index| index.listing(inner));
    match result {
        Ok(listing) => {
            send_listing(listing, sorted, tx);
            let _ = tx.send(Msg::Done(Ok(())));
        }
        // Left while the index was read: the list that wanted it is gone.
        Err(e) if filemar_fs::control::Cancelled::is(&e) => {}
        Err(e) => {
            let _ = tx.send(Msg::Done(Err(filemar_i18n::tf!("list.archive_cannot_read", e))));
        }
    }
}

/// Lists the trash: items named as they were, dated when they were deleted (the "Date deleted" column).
fn read_trash(sorted: Option<Sorting>, tx: &std::sync::mpsc::Sender<Msg>) {
    let entries = match filemar_platform::current().trash_bin().trash_items() {
        Ok(entries) => entries,
        Err(e) => {
            let _ = tx.send(Msg::Done(Err(filemar_i18n::tf!("list.trash_cannot_read", e))));
            return;
        }
    };
    let mut listing = Listing::with_capacity(entries.len());
    for e in &entries {
        let kind = if e.is_dir { ItemKind::Folder } else { ItemKind::File };
        let meta = filemar_fs::listing::ItemMeta { kind, size: e.size, modified: e.deleted, ..Default::default() };
        listing.push_os(&e.name, meta);
    }
    // Pushed in the entries' order: entry `k` is item `k`.
    let _ = tx.send(Msg::Note(ReadNote::Trash(ItemVec::from_vec(entries))));
    send_listing(listing, sorted, tx);
    let _ = tx.send(Msg::Done(Ok(())));
}

/// Lists This PC's drives, each a folder named by its root path.
fn read_drives(sorted: Option<Sorting>, tx: &std::sync::mpsc::Sender<Msg>) {
    let drives = filemar_platform::current().places().this_pc();
    let mut listing = Listing::with_capacity(drives.len());
    for drive in &drives {
        let meta = filemar_fs::listing::ItemMeta { kind: ItemKind::Folder, ..Default::default() };
        listing.push_os(drive.root.as_os_str(), meta);
    }
    // Pushed in the drives' order: drive `k` is item `k`.
    let _ = tx.send(Msg::Note(ReadNote::Drives(ItemVec::from_vec(drives))));
    send_listing(listing, sorted, tx);
    let _ = tx.send(Msg::Done(Ok(())));
}

/// Lists the items carrying `tag`: the index names them, each one is checked against its file (gone, or without
/// the tag any more: the index learns it and the item is left out).
fn read_tagged(tag: &TagId, sorted: Option<Sorting>, tx: &std::sync::mpsc::Sender<Msg>) {
    use crate::tag_index::{self, Msg as IndexMsg};
    let store = filemar_platform::current().tags();
    let found = tag_index::items_with(tag);
    let mut listing = Listing::with_capacity(found.len());
    let mut paths = ItemVec::with_capacity(found.len());
    for path in found {
        let (meta, tags) = match (std::fs::symlink_metadata(&path), store.read(&path)) {
            (Ok(meta), Ok(tags)) => (meta, tags),
            (Err(e), _) if e.kind() == std::io::ErrorKind::NotFound => {
                tag_index::forget(path);
                continue;
            }
            _ => continue,
        };
        if !tags.contains(tag) {
            tag_index::send_from_worker(IndexMsg::Set(path, tags));
            continue;
        }
        let Some(name) = path.file_name() else { continue };
        listing.push_os(name, filemar_fs::listing::meta_from_std(&meta));
        paths.push(path);
    }
    let _ = tx.send(Msg::Note(ReadNote::RealPaths(paths)));
    send_listing(listing, sorted, tx);
    let _ = tx.send(Msg::Done(Ok(())));
}

/// Lists the files of the result of compare job `id` as it stands now (fs's `compare::current_presence`: files that
/// are gone and groups left with one file leave it): item `i` is file `i` of that result.
fn read_compared(id: JobId, sorted: Option<Sorting>, tx: &std::sync::mpsc::Sender<Msg>) {
    use filemar_fs::compare::Presence;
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
                metas.push(Some(filemar_fs::listing::meta_from_std(&meta)));
                Presence::Here(files.identity(&file.path))
            }
            // Gone, or no longer a file.
            _ => {
                metas.push(None);
                Presence::Gone
            }
        })
        .collect();
    let (now, origin) = filemar_fs::compare::current_presence(compared, &presence);
    let mut listing = Listing::with_capacity(now.files.len());
    let mut paths = ItemVec::with_capacity(now.files.len());
    for (file, &i) in now.files.iter().zip(&origin) {
        let meta = metas[i as usize].unwrap_or(filemar_fs::listing::ItemMeta { size: file.size, ..Default::default() });
        let name = file.path.file_name().unwrap_or(file.path.as_os_str());
        listing.push_os(name, meta);
        // A compare job compares files on this computer.
        paths.push(LocalPath::from_system(file.path.clone()));
    }
    let _ = tx.send(Msg::Note(ReadNote::RealPaths(paths)));
    // One item per file of `now`, in its order: file `k` is item `k`.
    let origin = ItemVec::from_vec(origin);
    let shown = Arc::new(crate::compared::Shown { result: now, origin });
    let _ = tx.send(Msg::Note(ReadNote::Compared(result.clone(), shown)));
    send_listing(listing, sorted, tx);
    let _ = tx.send(Msg::Done(Ok(())));
}

/// Lists a folder on a server (connected through the shared connection; a login the user must give fails).
fn read_remote(
    remote: &filemar_fs::server::RemotePath,
    visit: &mut dyn FnMut(&std::ffi::OsStr, filemar_fs::listing::ItemMeta),
    stop: &Control,
) -> Result<(), ReadFailure> {
    use filemar_fs::server::RemoteHub as _;
    let fs = filemar_remote::hub().connect(&remote.server)?;
    Ok(fs.list(&remote.path, &mut |name, meta| visit(name.as_ref(), meta), stop)?)
}

/// Why a folder read failed.
enum ReadFailure {
    /// The folder's server needs the user first (a password, a host key to accept).
    NeedsUser(ConnectProblem),
    Io(IoFailure),
}

impl From<std::io::Error> for ReadFailure {
    fn from(e: std::io::Error) -> Self {
        ReadFailure::Io(e.into())
    }
}

impl From<ConnectError> for ReadFailure {
    fn from(e: ConnectError) -> Self {
        match e {
            ConnectError::NeedsUser(problem) => ReadFailure::NeedsUser(problem),
            ConnectError::Failed(e) => ReadFailure::Io(e),
        }
    }
}

impl ReadFailure {
    /// What happened, in plain words for the user.
    fn describe(&self) -> String {
        let e = match self {
            ReadFailure::NeedsUser(problem) => return problem.to_string(),
            ReadFailure::Io(e) => e,
        };
        match e.kind() {
            std::io::ErrorKind::NotFound => t("list.folder_does_not_exist").into(),
            std::io::ErrorKind::PermissionDenied => t("list.do_not_have_permission").into(),
            _ => filemar_i18n::tf!("list.folder_cannot_read", e),
        }
    }
}

/// Sends a read's `listing`: with `sorted`, as one [`Msg::Complete`] with its order; else as a batch (none when
/// empty).
fn send_listing(listing: Listing, sorted: Option<Sorting>, tx: &std::sync::mpsc::Sender<Msg>) {
    match sorted {
        Some((order_by, folders)) => {
            let mut order: Vec<ItemIx> = listing.ixs().collect();
            listing::sort_indices(&listing, &mut order, order_by, folders);
            let _ = tx.send(Msg::Complete { listing, order, sort: order_by, folders });
        }
        None if !listing.is_empty() => {
            let _ = tx.send(Msg::Batch(listing));
        }
        None => {}
    }
}
