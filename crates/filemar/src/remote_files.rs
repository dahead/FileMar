//! Local copies of files on servers, for what needs a file on this computer: the preview (kept and reused while
//! the file on the server stays the same) and opening a file (a fresh copy per open, watched for saved changes,
//! which the window offers to upload). They live in filemar's own temporary folder, closed to other users and
//! removed at exit; a copy keeps the file's name, so applications see the right type. Items inside archives are
//! extracted there the same way when they leave the archive (open, copy: [`materialize`]); what keeps them from
//! becoming files here is a [`MaterializeError`].

use filemar_fs::archive::{ArchiveFile, Existing, ExtractError};
use filemar_fs::control::{Cancelled, Control};
use filemar_fs::path::{ArchivePath, ItemLocation, ItemPath, LocalPath, Place};
use filemar_fs::server::{RemoteHub as _, RemotePath};
use filemar_fs::stamp::FileStamp;
use filemar_fs::transfer::{
    self, FixedDecision, IoFailure, OpContext, OpError, OpRequest, Progress, Resolution, TransferMode,
};
use filemar_i18n::t;
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, Once, OnceLock};

/// Why items could not be made files on this computer ([`materialize`], [`open_path`]); worded where it is shown.
#[derive(Clone, Debug)]
pub(crate) enum MaterializeError {
    /// An item of an archive could not be extracted: the item and the system's reason.
    Extract(Box<ExtractError>),
    /// A file on a server could not be downloaded.
    Download(Box<OpError>),
    /// Archives nested deeper than filemar unpacks.
    TooDeep,
    /// The item lies nowhere a file can be made from (a virtual place's item; inside an archive, where only
    /// [`materialize`] extracts).
    NotHere,
    /// The item is no file (a server's root).
    NotAFile,
    /// Stopped before the copies were whole.
    Stopped,
    /// The system failed (the temporary folder, the archive, the connection).
    Io(IoFailure),
}

impl From<io::Error> for MaterializeError {
    fn from(e: io::Error) -> Self {
        if Cancelled::is(&e) { MaterializeError::Stopped } else { MaterializeError::Io(e.into()) }
    }
}

impl std::fmt::Display for MaterializeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MaterializeError::Extract(e) => write!(f, "{}: {}", e.path, e.error),
            MaterializeError::Download(e) => e.fmt(f),
            MaterializeError::TooDeep => f.write_str(t("archive.nested_too_deeply")),
            MaterializeError::NotHere => crate::archive::NotOnThisComputer.fmt(f),
            MaterializeError::NotAFile => f.write_str(t("common.not_regular_file")),
            MaterializeError::Stopped => Cancelled.fmt(f),
            MaterializeError::Io(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for MaterializeError {}

/// Largest file the preview downloads.
pub(crate) const PREVIEW_MAX: u64 = 32 * 1024 * 1024;

/// The cached preview copy of the server file `remote` (downloaded when missing or changed); `Ok(None)` when the
/// file is larger than `max`. Blocking: workers only.
pub(crate) fn preview_copy(remote: &RemotePath, max: u64) -> Result<Option<LocalPath>, MaterializeError> {
    let fs = filemar_remote::hub().connect(&remote.server).map_err(io::Error::from)?;
    let meta = fs.stat(&remote.path)?.meta;
    if meta.size > max {
        return Ok(None);
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (remote, FileStamp::listed(&meta)).hash(&mut h);
    // In filemar's own temporary folder.
    let folder = filemar_platform::temp::TempCache::RemotePreview.folder(h.finish())?;
    let (copy, folder) = (LocalPath::from_system(folder.join(remote.name())), LocalPath::from_system(folder));
    if copy.is_file() {
        return Ok(Some(copy));
    }
    download(vec![remote.clone()], &folder)?;
    Ok(Some(copy))
}

/// Fresh copies of the server files `remotes` in a new temporary folder, in the order given (a server's root, no
/// file, has none). Blocking.
fn open_copies(remotes: Vec<RemotePath>) -> Result<Vec<RemoteCopy>, MaterializeError> {
    // In filemar's own temporary folder.
    let folder = LocalPath::from_system(filemar_platform::temp::TempArea::RemoteOpen.new_folder()?);
    download(remotes.clone(), &folder)?;
    let copy =
        |remote: RemotePath| (!remote.is_root()).then(|| RemoteCopy { local: folder.join(remote.name()), remote });
    Ok(remotes.into_iter().filter_map(copy).collect())
}

/// Downloads the server items `sources` into `folder` (created) with the transfer engine; a file already there is
/// replaced.
fn download(sources: Vec<RemotePath>, folder: &LocalPath) -> Result<(), MaterializeError> {
    std::fs::create_dir_all(folder)?;
    let platform = filemar_platform::current();
    let sources = sources.into_iter().map(ItemPath::Remote).collect();
    let target = ItemPath::Local(folder.clone());
    let request = OpRequest::Transfer { mode: TransferMode::Copy, sources, target };
    let ctx = OpContext {
        case: platform.path_case(),
        trash: platform.trash_bin().trash(),
        files: platform.files(),
        conflicts: std::sync::Arc::new(FixedDecision(Resolution::Replace)),
        hub: Some(filemar_remote::hub()),
    };
    let outcome = transfer::run(&request, &ctx, &Control::new(), &Progress::default());
    match outcome.errors.into_iter().next() {
        Some(e) => Err(MaterializeError::Download(Box::new(e))),
        None => Ok(()),
    }
}

/// A local copy of a server file: the file on this computer that applications open, and the file on the server it
/// was downloaded from (where saved changes are uploaded to).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RemoteCopy {
    pub(crate) local: LocalPath,
    pub(crate) remote: RemotePath,
}

/// Hears that a local copy of a server file was saved with changes. Called on the watch thread.
/// Tells the list a file was opened from that its copy changed; false when that list is gone (its tab closed).
pub(crate) type Notify = Arc<dyn Fn(RemoteCopy) -> bool + Send + Sync>;

/// The opened copies of server files, checked for saved changes by one thread of their own, and where saved changes
/// whose list is gone go: the window used last asks about them ([`start`]), so an edit is never left unasked.
struct Copies {
    watched: Mutex<Vec<Watched>>,
    orphans: futures::channel::mpsc::UnboundedSender<RemoteCopy>,
    /// The checking thread starts with the first watched copy.
    poller: Once,
}

/// The process' copies, made by [`start`]. A static, not a GPUI global: the workers that open copies are also started
/// by view code without a context (the list's open), and the checking thread reads them.
static COPIES: OnceLock<Copies> = OnceLock::new();

/// Starts the foreground task that hands saved changes no list took to `ask`, which asks about the upload in the
/// window used last.
pub(crate) fn start(ask: fn(RemoteCopy, &mut gpui::App), cx: &mut gpui::App) {
    use futures::StreamExt as _;
    let (tx, mut rx) = futures::channel::mpsc::unbounded();
    let copies = Copies { watched: Mutex::new(Vec::new()), orphans: tx, poller: Once::new() };
    if COPIES.set(copies).is_err() {
        return;
    }
    cx.spawn(async move |cx| {
        while let Some(copy) = rx.next().await {
            cx.update(|cx| ask(copy, cx));
        }
    })
    .detach();
}

/// Connects (without the user) and returns the folder to show for `remote`: its folder, or where the login starts.
/// Blocking.
pub(crate) fn start_folder(mut remote: RemotePath) -> io::Result<Place> {
    let fs = filemar_remote::hub().connect(&remote.server)?;
    if remote.is_root() {
        remote.path = fs.home()?;
    }
    Ok(Place::Remote(remote))
}

/// How often the opened copies are checked.
const POLL: std::time::Duration = std::time::Duration::from_secs(2);

struct Watched {
    copy: RemoteCopy,
    /// The copy as last uploaded or downloaded (`None`: it could not be read).
    stamp: Option<FileStamp>,
    /// A change seen at the last check: reported once it has not changed for one more check (editors write in
    /// several steps).
    pending: Option<FileStamp>,
    notify: Notify,
}

/// The stamp of the copy at `path`; `None` when it cannot be read.
fn stamp(path: &Path) -> Option<FileStamp> {
    FileStamp::read(path).ok()
}

/// The local path to open for `item`: the item itself on this computer, or a fresh copy of a server file, watched
/// for saved changes (`notify`); an error inside an archive. Blocking.
pub(crate) fn open_path(item: &ItemLocation, notify: Option<&Notify>) -> Result<LocalPath, MaterializeError> {
    let remote = match item {
        ItemLocation::Local(path) => return Ok(path.clone()),
        ItemLocation::Remote(remote) => remote.clone(),
        ItemLocation::InArchive(_) => return Err(MaterializeError::NotHere),
    };
    // No copy without a name: the server's root is no file.
    let copy = open_copies(vec![remote])?.pop().ok_or(MaterializeError::NotAFile)?;
    let local = copy.local.clone();
    if let Some(notify) = notify {
        watch(copy, notify.clone());
    }
    Ok(local)
}

/// [`open_path`] for an item read from a path that may name no item (a virtual place): an error for that.
pub(crate) fn open_local(item: Option<&ItemLocation>, notify: Option<&Notify>) -> Result<LocalPath, MaterializeError> {
    open_path(item.ok_or(MaterializeError::NotHere)?, notify)
}

/// Watches `copy` for saved changes (not before [`start`]).
fn watch(copy: RemoteCopy, notify: Notify) {
    let Some(copies) = COPIES.get() else { return };
    let stamp = stamp(&copy.local);
    copies.watched.lock().unwrap_or_else(|e| e.into_inner()).push(Watched { copy, stamp, pending: None, notify });
    copies.poller.call_once(|| {
        // Without the thread saved changes to the copies would be lost unnoticed: the user is told.
        if let Err(e) = filemar_ui_base::worker::service("remote-edits", move || poll(copies)) {
            filemar_ui_base::trace::log(&format!("filemar: cannot start the remote-edits thread: {e}"));
            filemar_ui_base::notice::error(filemar_i18n::tf!("remote.edits_not_watched", e));
        }
    });
}

/// Checks the opened copies forever (one thread; nothing to do while none is open).
fn poll(copies: &Copies) {
    loop {
        std::thread::sleep(POLL);
        let mut changed = Vec::new();
        {
            let mut watched = copies.watched.lock().unwrap_or_else(|e| e.into_inner());
            // A copy that is gone (filemar's temporary folder is removed at exit) is not watched any more.
            watched.retain(|w| w.copy.local.exists());
            for w in watched.iter_mut() {
                let now = stamp(&w.copy.local);
                if now == w.stamp {
                    w.pending = None;
                } else if now == w.pending {
                    w.stamp = now;
                    w.pending = None;
                    changed.push((w.copy.clone(), w.notify.clone()));
                } else {
                    w.pending = now;
                }
            }
        }
        for (copy, notify) in changed {
            if !notify(copy.clone()) {
                let _ = copies.orphans.unbounded_send(copy);
            }
        }
    }
}

/// The items as files on this computer: those inside archives extracted into a new temporary folder, files on a
/// server downloaded into one, the others as they are (first, in the order given). Blocking; call it from a worker.
pub(crate) fn materialize(items: &[ItemLocation]) -> Result<Vec<LocalPath>, MaterializeError> {
    materialize_with(items, &Control::new(), &mut |_| {})
}

/// [`materialize`], stopped by `control` (then failing with [`MaterializeError::Stopped`]); `made` hears of the temporary folder of
/// the extracted items as soon as it exists (whoever started it removes it when the copies are not needed after
/// all).
pub(crate) fn materialize_with(
    items: &[ItemLocation],
    control: &Control,
    made: &mut dyn FnMut(&Path),
) -> Result<Vec<LocalPath>, MaterializeError> {
    let mut by_archive: BTreeMap<ArchiveFile, Vec<ArchivePath>> = BTreeMap::new();
    let mut remotes = Vec::new();
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        match item {
            ItemLocation::Local(path) => out.push(path.clone()),
            ItemLocation::Remote(remote) => remotes.push(remote.clone()),
            ItemLocation::InArchive(at) => {
                let at = crate::archive::resolve_nested_item(at)?;
                by_archive.entry(at.archive()).or_default().push(at.inner);
            }
        }
    }
    if !remotes.is_empty() {
        // Files on a server: fresh local copies.
        out.extend(open_copies(remotes)?.into_iter().map(|copy| copy.local));
    }
    if by_archive.is_empty() {
        return Ok(out);
    }
    // In filemar's own temporary folder: closed to other users, removed when filemar exits.
    let temp = filemar_platform::temp::TempArea::Extracted.new_folder()?;
    made(&temp);
    for (archive, items) in by_archive {
        let files = filemar_platform::current().files();
        let result = filemar_fs::archive::extract(&archive, &items, &temp, Existing::Keep, control, files.as_ref())?;
        // Stopped, the copies are partial: no result rather than one that looks whole.
        if result.cancelled {
            return Err(MaterializeError::Stopped);
        }
        if let Some(e) = result.errors.into_iter().next() {
            return Err(MaterializeError::Extract(Box::new(e)));
        }
        // Extracted into filemar's own temporary folder.
        out.extend(result.created.into_iter().map(LocalPath::from_system));
    }
    Ok(out)
}
