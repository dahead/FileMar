//! Local copies of files on servers, for what needs a file on this computer: the preview (kept and reused while
//! the file on the server stays the same) and opening a file (a fresh copy per open, watched for saved changes,
//! which the window offers to upload). They live in filemar's own temporary folder, closed to other users and
//! removed at exit; a copy keeps the file's name, so applications see the right type. Items inside archives are
//! extracted there the same way when they leave the archive (open, copy: [`materialize`]).

use filemar_fs::archive::Existing;
use filemar_fs::control::Control;
use filemar_fs::path::{ArchivePath, ItemLocation, ItemPath, LocalPath, Place};
use filemar_fs::server::{RemoteHub as _, RemotePath};
use filemar_fs::transfer::{self, FixedDecision, OpContext, OpKind, OpRequest, Progress, Resolution};
use filemar_i18n::t;
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, Once, OnceLock};

/// Largest file the preview downloads.
pub(crate) const PREVIEW_MAX: u64 = 32 * 1024 * 1024;

/// The cached preview copy of the server file `remote` (downloaded when missing or changed); `Ok(None)` when the
/// file is larger than `max`. Blocking: workers only.
pub(crate) fn preview_copy(remote: &RemotePath, max: u64) -> io::Result<Option<LocalPath>> {
    let fs = filemar_remote::hub().connect(&remote.server)?;
    let meta = fs.stat(&remote.path)?.meta;
    if meta.size > max {
        return Ok(None);
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    remote.hash(&mut h);
    (meta.size, meta.modified).hash(&mut h);
    // In filemar's own temporary folder.
    let folder = filemar_platform::temp::dir()?.join("remote-preview").join(format!("{:016x}", h.finish()));
    let (copy, folder) = (LocalPath::from_system(folder.join(remote.name())), LocalPath::from_system(folder));
    if copy.is_file() {
        return Ok(Some(copy));
    }
    download(vec![remote.clone()], &folder)?;
    Ok(Some(copy))
}

/// Fresh copies of the server files `remotes` in a new temporary folder, in the order given (a server's root, no
/// file, has none). Blocking.
fn open_copies(remotes: Vec<RemotePath>) -> io::Result<Vec<RemoteCopy>> {
    // In filemar's own temporary folder.
    let folder = LocalPath::from_system(filemar_platform::temp::subfolder("remote")?);
    download(remotes.clone(), &folder)?;
    let copy =
        |remote: RemotePath| (!remote.is_root()).then(|| RemoteCopy { local: folder.join(remote.name()), remote });
    Ok(remotes.into_iter().filter_map(copy).collect())
}

/// Downloads the server items `sources` into `folder` (created) with the transfer engine; a file already there is
/// replaced.
fn download(sources: Vec<RemotePath>, folder: &LocalPath) -> io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let platform = filemar_platform::current();
    let sources = sources.into_iter().map(ItemPath::Remote).collect();
    let request = OpRequest { kind: OpKind::Copy, sources, target: Some(ItemPath::Local(folder.clone())) };
    let ctx = OpContext {
        case: platform.path_case(),
        trash: platform.trash_bin().trash(),
        files: platform.files(),
        conflicts: std::sync::Arc::new(FixedDecision(Resolution::Replace)),
        hub: Some(filemar_remote::hub()),
    };
    let outcome = transfer::run(&request, &ctx, &Control::new(), &Progress::default());
    match outcome.errors.first() {
        Some(e) => Err(io::Error::other(format!("{}: {}", e.path.display(), e.message))),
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
    /// Size and time of the copy as last uploaded or downloaded.
    stamp: Option<(u64, std::time::SystemTime)>,
    /// A change seen at the last check: reported once it has not changed for one more check (editors write in
    /// several steps).
    pending: Option<(u64, std::time::SystemTime)>,
    notify: Notify,
}

fn stamp(path: &Path) -> Option<(u64, std::time::SystemTime)> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()?))
}

/// The local path to open for `item`: the item itself on this computer, or a fresh copy of a server file, watched
/// for saved changes (`notify`); an error inside an archive. Blocking.
pub(crate) fn open_path(item: &ItemLocation, notify: Option<&Notify>) -> io::Result<LocalPath> {
    let remote = match item {
        ItemLocation::Local(path) => return Ok(path.clone()),
        ItemLocation::Remote(remote) => remote.clone(),
        ItemLocation::InArchive(_) => {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, t("common.not_on_this_computer")));
        }
    };
    // No copy without a name: the server's root is no file.
    let not_file = || io::Error::new(io::ErrorKind::InvalidInput, t("common.not_regular_file"));
    let copy = open_copies(vec![remote])?.pop().ok_or_else(not_file)?;
    let local = copy.local.clone();
    if let Some(notify) = notify {
        watch(copy, notify.clone());
    }
    Ok(local)
}

/// [`open_path`] for an item read from a path that may name no item (a virtual place): an error for that.
pub(crate) fn open_local(item: Option<&ItemLocation>, notify: Option<&Notify>) -> io::Result<LocalPath> {
    let not_here = || io::Error::new(io::ErrorKind::InvalidInput, t("common.not_on_this_computer"));
    open_path(item.ok_or_else(not_here)?, notify)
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
pub(crate) fn materialize(items: &[ItemLocation]) -> io::Result<Vec<LocalPath>> {
    materialize_with(items, &Control::new(), &mut |_| {})
}

/// [`materialize`], stopped by `control` (then failing with `Cancelled`); `made` hears of the temporary folder of
/// the extracted items as soon as it exists (whoever started it removes it when the copies are not needed after
/// all).
pub(crate) fn materialize_with(
    items: &[ItemLocation],
    control: &Control,
    made: &mut dyn FnMut(&Path),
) -> io::Result<Vec<LocalPath>> {
    let mut by_archive: BTreeMap<LocalPath, Vec<ArchivePath>> = BTreeMap::new();
    let mut remotes = Vec::new();
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        match item {
            ItemLocation::Local(path) => out.push(path.clone()),
            ItemLocation::Remote(remote) => remotes.push(remote.clone()),
            ItemLocation::InArchive(at) => {
                let at = crate::archive::resolve_nested(at)?;
                by_archive.entry(at.file).or_default().push(at.inner);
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
    let temp = filemar_platform::temp::subfolder("zip")?;
    made(&temp);
    for (archive, items) in by_archive {
        let files = filemar_platform::current().files();
        let result = filemar_fs::archive::extract(&archive, &items, &temp, Existing::Keep, control, files.as_ref())?;
        // Stopped, the copies are partial: no result rather than one that looks whole.
        if result.cancelled {
            return Err(filemar_fs::control::Cancelled.into());
        }
        if let Some((name, e)) = result.errors.first() {
            return Err(io::Error::other(format!("{name}: {e}")));
        }
        // Extracted into filemar's own temporary folder.
        out.extend(result.created.into_iter().map(LocalPath::from_system));
    }
    Ok(out)
}
