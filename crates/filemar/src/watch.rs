//! Folder watcher (`notify`, non-recursive), one per process as a GPUI global: every file list registers the folder
//! it shows with its [`Listener`] ([`FolderWatch::show`]), every window the folders expanded in its navigation pane
//! ([`FolderWatch::watch_for_window`]). This is the one path on which "a folder changed" travels: the lists showing
//! the folder merge the change, and every window hears of it (the window layer installs how:
//! [`on_every_change`]) for what it keeps of folders besides the lists. The changed entries of a folder are reported once its events have been quiet
//! for [`DEBOUNCE`], so a burst of changes (copying 1,000 files) is applied in one go. Only the named entries are
//! read again ([`Changed::Entries`]); a full reload ([`Changed::All`]) happens only when the folder itself changed,
//! the watcher lost events, or too much changed. Access events (opening and reading files – including filemar's own
//! thumbnails) are ignored.

use filemar_fs::path::LocalPath;
use futures::StreamExt as _;
use futures::channel::mpsc::UnboundedSender;
use gpui::{AnyWeakEntity, App, BorrowAppContext as _, Context, Global, WeakEntity};
use notify::event::ModifyKind;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

const DEBOUNCE: Duration = Duration::from_millis(30);
/// A folder that changes continuously is still updated at least this often.
const MAX_DELAY: Duration = Duration::from_millis(500);
/// More distinct changed entries than this in one batch: reading the folder again is cheaper.
const MAX_ENTRIES: usize = 20_000;
/// How often the watcher thread looks whether a watched folder that was deleted or moved away is there again.
const GONE_POLL: Duration = Duration::from_secs(1);
/// How long the watcher thread waits before it tries again to watch a folder whose watch failed.
const FAILED_RETRY: Duration = Duration::from_secs(30);

#[derive(Clone)]
pub(crate) enum Changed {
    /// These entries of the folder changed, appeared or disappeared.
    Entries(Vec<OsString>),
    /// Read the whole folder again.
    All,
}

/// What hears of the changes of the folder a list shows, with the list it belongs to (dropped once that is gone).
#[derive(Clone)]
pub(crate) struct Listener {
    owner: AnyWeakEntity,
    hear: Rc<Hear>,
}

/// What a [`Listener`] does with a change.
type Hear = dyn Fn(&Changed, &mut App);

impl Listener {
    /// Calls `hear` on `owner` (while it lives) with each change.
    pub(crate) fn new<T: 'static>(owner: WeakEntity<T>, hear: fn(&mut T, Changed, &mut Context<T>)) -> Self {
        let weak = owner.clone();
        let hear = Rc::new(move |what: &Changed, cx: &mut App| {
            let _ = weak.update(cx, |t, cx| hear(t, what.clone(), cx));
        });
        Listener { owner: owner.into(), hear }
    }
}

/// How every window hears of a folder's change; installed once by the window layer ([`on_every_change`]).
struct EveryChange(fn(&Path, &Changed, &mut App));

impl Global for EveryChange {}

/// Installs how every window hears of a folder's change (once, at the start).
pub(crate) fn on_every_change(tell: fn(&Path, &Changed, &mut App), cx: &mut App) {
    cx.set_global(EveryChange(tell));
}

enum Event {
    Path(PathBuf),
    /// The watcher lost events: every watched folder may have changed.
    Rescan,
}

/// A folder with changes not delivered yet.
struct Dirty {
    folder: PathBuf,
    pending: Pending,
    first: Instant,
    last: Instant,
}

/// What changed in a folder so far.
enum Pending {
    /// The changed names, each once: a file written continuously sends an event per write, and repeats must
    /// neither allocate nor count towards [`MAX_ENTRIES`].
    Entries(HashSet<OsString>),
    All,
}

/// A list and the folder it shows.
struct ShownFolder {
    listener: Listener,
    folder: LocalPath,
}

/// A window and the folders expanded in its navigation pane.
struct WindowFolders {
    window: AnyWeakEntity,
    folders: Vec<PathBuf>,
}

/// A settled change: the folder, the lists showing it and what changed.
struct Settled {
    folder: PathBuf,
    listeners: Vec<Listener>,
    changed: Changed,
}

/// The folders to watch, for the watcher thread; `of_lists` are those a list shows (a failure there is told).
struct Wanted {
    folders: Vec<PathBuf>,
    of_lists: Vec<PathBuf>,
}

/// What the watcher thread is asked or told.
enum Request {
    /// Watch exactly these folders.
    Wanted(Wanted),
    /// The item at this path was deleted, moved or renamed. If it is a watched folder, the system dropped its
    /// watch (or reports under a path that is no longer the folder's): it is watched again once a folder is there.
    Gone(PathBuf),
}

/// How the watcher thread reports a folder it watches again after it was gone: as a change of the folder itself,
/// so the lists showing it read it again.
struct Back {
    events: Sender<Event>,
    wake: UnboundedSender<()>,
}

impl Back {
    fn changed(&self, folder: &Path) {
        let _ = self.events.send(Event::Path(folder.to_path_buf()));
        let _ = self.wake.unbounded_send(());
    }
}

pub(crate) struct FolderWatch {
    /// To the thread that owns the OS watcher: adding a watch is I/O (an unreachable share blocks for its
    /// timeout), never done on the UI thread. `None` when the watcher could not be made.
    requests: Option<Sender<Request>>,
    rx: Receiver<Event>,
    /// The lists and the folder each shows (empty: nothing to watch).
    lists: Vec<ShownFolder>,
    /// The windows and the folders expanded in the navigation pane of each.
    windows: Vec<WindowFolders>,
    /// Folders asked of the watcher thread (the events of others are ignored).
    watched: Vec<PathBuf>,
    dirty: Vec<Dirty>,
}

impl Global for FolderWatch {}

impl FolderWatch {
    /// The process's watcher, started on first use with the task that delivers the changes.
    fn ensure(cx: &mut App) {
        if cx.has_global::<FolderWatch>() {
            return;
        }
        let (wake_tx, mut wake_rx) = futures::channel::mpsc::unbounded::<()>();
        let (tx, rx) = channel();
        let (requests, wanted) = channel::<Request>();
        let back = Back { events: tx.clone(), wake: wake_tx.clone() };
        let gone = requests.clone();
        let watcher = notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
            let Ok(event) = result else {
                let _ = tx.send(Event::Rescan);
                let _ = wake_tx.unbounded_send(());
                return;
            };
            if matches!(event.kind, EventKind::Access(_)) {
                return;
            }
            if event.need_rescan() {
                let _ = tx.send(Event::Rescan);
            }
            if matches!(event.kind, EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_))) {
                for path in &event.paths {
                    let _ = gone.send(Request::Gone(path.clone()));
                }
            }
            for path in event.paths {
                let _ = tx.send(Event::Path(path));
            }
            let _ = wake_tx.unbounded_send(());
        });
        let watcher = watcher
            .map_err(|e| filemar_ui_base::notice::error(filemar_i18n::tf!("list.changes_folders_do_not", e)))
            .ok();
        let requests = watcher.and_then(|watcher| {
            let thread = filemar_ui_base::worker::service("watch", move || keep_watching(watcher, wanted, back));
            thread.ok().map(|_| requests)
        });
        cx.set_global(FolderWatch {
            requests,
            rx,
            lists: Vec::new(),
            windows: Vec::new(),
            watched: Vec::new(),
            dirty: Vec::new(),
        });
        cx.spawn(async move |cx| {
            while wake_rx.next().await.is_some() {
                // Deliver once the folder has been quiet; events arriving meanwhile only move the time.
                loop {
                    while wake_rx.try_recv().is_ok() {}
                    let (changed, wait) = cx.update_global::<FolderWatch, _>(|w, _| w.changed());
                    cx.update(|cx| deliver(changed, cx));
                    let Some(wait) = wait else { break };
                    cx.background_executor().timer(wait).await;
                }
            }
        })
        .detach();
    }

    /// The list of `list` now shows `folder` (`None`: nothing, or a folder that cannot be watched: ZIP, virtual).
    pub(crate) fn show(list: Listener, folder: Option<&LocalPath>, cx: &mut App) {
        FolderWatch::ensure(cx);
        cx.update_global::<FolderWatch, _>(|w, _| {
            let id = list.owner.entity_id();
            w.lists.retain(|l| l.listener.owner.entity_id() != id && l.listener.owner.is_upgradable());
            if let Some(folder) = folder {
                w.lists.push(ShownFolder { listener: list, folder: folder.clone() });
            }
            w.sync();
        });
    }

    /// `window` now has `folders` expanded in its navigation pane (all of them, replacing the ones before).
    pub(crate) fn watch_for_window(window: AnyWeakEntity, folders: Vec<PathBuf>, cx: &mut App) {
        FolderWatch::ensure(cx);
        cx.update_global::<FolderWatch, _>(|w, _| {
            w.windows.retain(|o| o.window.entity_id() != window.entity_id() && o.window.is_upgradable());
            if !folders.is_empty() {
                w.windows.push(WindowFolders { window, folders });
            }
            w.sync();
        });
    }

    /// The list `id` went away (its tab closed).
    pub(crate) fn forget(id: gpui::EntityId, cx: &mut App) {
        if cx.has_global::<FolderWatch>() {
            cx.update_global::<FolderWatch, _>(|w, _| {
                w.lists.retain(|l| l.listener.owner.entity_id() != id);
                w.sync();
            });
        }
    }

    /// Asks the watcher thread to watch exactly the folders of the registered lists and windows (closed windows
    /// and lists that went away are dropped here).
    fn sync(&mut self) {
        let Some(requests) = &self.requests else { return };
        self.windows.retain(|w| w.window.is_upgradable());
        let mut wanted: Vec<PathBuf> = Vec::with_capacity(self.lists.len());
        let of_lists = self.lists.iter().map(|l| l.folder.as_path());
        for folder in of_lists.chain(self.windows.iter().flat_map(|w| w.folders.iter().map(PathBuf::as_path))) {
            if !wanted.iter().any(|w| w == folder) {
                wanted.push(folder.to_path_buf());
            }
        }
        // Sent even when nothing changed: the thread tries the folders again that could not be watched before.
        self.watched = wanted.clone();
        let of_lists = self.lists.iter().map(|l| l.folder.to_path_buf()).collect();
        let _ = requests.send(Request::Wanted(Wanted { folders: wanted, of_lists }));
    }

    fn mark(&mut self, folder: &Path, entry: Option<&OsStr>, now: Instant) {
        let i = match self.dirty.iter().position(|d| d.folder == folder) {
            Some(i) => i,
            None => {
                let pending = Pending::Entries(HashSet::new());
                self.dirty.push(Dirty { folder: folder.to_path_buf(), pending, first: now, last: now });
                self.dirty.len() - 1
            }
        };
        let d = &mut self.dirty[i];
        d.last = now;
        let Pending::Entries(entries) = &mut d.pending else { return };
        match entry {
            Some(name) if entries.contains(name) => {}
            Some(name) if entries.len() < MAX_ENTRIES => {
                entries.insert(name.to_owned());
            }
            _ => d.pending = Pending::All,
        }
    }

    /// The lists of folders whose changes have settled, with what changed, and how long until the next folder
    /// settles.
    fn changed(&mut self) -> (Vec<Settled>, Option<Duration>) {
        let now = Instant::now();
        while let Ok(event) = self.rx.try_recv() {
            match event {
                Event::Rescan => {
                    for folder in self.watched.clone() {
                        self.mark(&folder, None, now);
                    }
                }
                Event::Path(path) => {
                    if self.watched.contains(&path) {
                        // The folder itself changed (deleted, renamed, attributes).
                        self.mark(&path, None, now);
                    }
                    // Also when the path is a watched folder itself: it is an entry of its watched parent, too.
                    if let (Some(parent), Some(name)) = (path.parent(), path.file_name())
                        && self.watched.iter().any(|w| w == parent)
                    {
                        self.mark(parent, Some(name), now);
                    }
                }
            }
        }
        let mut out = Vec::new();
        let mut wait = None::<Duration>;
        let mut i = 0;
        while i < self.dirty.len() {
            let d = &self.dirty[i];
            let due = (d.last + DEBOUNCE).min(d.first + MAX_DELAY);
            if due > now {
                let left = due - now;
                wait = Some(wait.map_or(left, |w| w.min(left)));
                i += 1;
                continue;
            }
            let d = self.dirty.swap_remove(i);
            let changed = match d.pending {
                Pending::All => Changed::All,
                Pending::Entries(entries) => {
                    let mut entries: Vec<OsString> = entries.into_iter().collect();
                    entries.sort_unstable();
                    Changed::Entries(entries)
                }
            };
            let listeners =
                self.lists.iter().filter(|l| l.folder.as_path() == d.folder).map(|l| l.listener.clone()).collect();
            out.push(Settled { folder: d.folder, listeners, changed });
        }
        (out, wait)
    }
}

/// The watcher thread: watches the newest wanted folders. A folder that could not be watched is not counted as
/// watched and is tried again by a request after [`FAILED_RETRY`] (the limit of watches may have room by then), after
/// the folders not tried yet: a folder on a hanging share, whose try blocks for the share's timeout, holds up neither
/// every request nor the watch of a folder just shown. A watched folder that
/// was deleted or moved away is looked for every [`GONE_POLL`] and watched again once a folder is at its path
/// (`rm -rf build && mkdir build`), which counts as a change of the folder.
fn keep_watching(mut watcher: RecommendedWatcher, requests: Receiver<Request>, back: Back) {
    let mut watched: Vec<PathBuf> = Vec::new();
    // Watched folders whose watch the system dropped, still wanted.
    let mut gone: Vec<PathBuf> = Vec::new();
    // Wanted folders whose watch failed, with when to try again.
    let mut failed: Vec<(PathBuf, Instant)> = Vec::new();
    // A folder a list shows could not be watched, and the user was told (once: the reason is one for all).
    let mut failure_told = false;
    loop {
        let request = match gone.is_empty() {
            true => requests.recv().map_err(|_| RecvTimeoutError::Disconnected),
            false => requests.recv_timeout(GONE_POLL),
        };
        let mut wanted = None;
        match request {
            Ok(request) => {
                for request in std::iter::once(request).chain(requests.try_iter()) {
                    match request {
                        Request::Wanted(newer) => wanted = Some(newer),
                        Request::Gone(path) => {
                            if let Some(i) = watched.iter().position(|w| *w == path) {
                                watched.swap_remove(i);
                                let _ = watcher.unwatch(&path);
                                gone.push(path);
                            }
                        }
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if let Some(wanted) = wanted {
            for old in &watched {
                if !wanted.folders.contains(old) {
                    let _ = watcher.unwatch(old);
                }
            }
            gone.retain(|g| wanted.folders.contains(g));
            failed.retain(|(f, _)| wanted.folders.contains(f));
            let mut now = Vec::with_capacity(wanted.folders.len());
            let mut retry = Vec::new();
            let started = Instant::now();
            for new in wanted.folders {
                if watched.contains(&new) {
                    now.push(new);
                    continue;
                }
                // Looked for below, every time.
                if gone.contains(&new) {
                    continue;
                }
                match failed.iter().find(|(f, _)| *f == new) {
                    Some((_, at)) if *at > started => {}
                    Some(_) => retry.push(new),
                    None => try_watch(&mut watcher, new, &wanted.of_lists, &mut now, &mut failed, &mut failure_told),
                }
            }
            for new in retry {
                try_watch(&mut watcher, new, &wanted.of_lists, &mut now, &mut failed, &mut failure_told);
            }
            watched = now;
        }
        gone.retain(|folder| {
            if !folder.is_dir() || watcher.watch(folder, RecursiveMode::NonRecursive).is_err() {
                return true;
            }
            watched.push(folder.clone());
            back.changed(folder);
            false
        });
    }
}

/// Watches `folder`: once watched it goes to `watched`, else to `failed` with the time of its next try. A failure
/// in a folder a list shows is told (once, `failure_told`).
fn try_watch(
    watcher: &mut RecommendedWatcher,
    folder: PathBuf,
    of_lists: &[PathBuf],
    watched: &mut Vec<PathBuf>,
    failed: &mut Vec<(PathBuf, Instant)>,
    failure_told: &mut bool,
) {
    failed.retain(|(f, _)| *f != folder);
    match watcher.watch(&folder, RecursiveMode::NonRecursive) {
        Ok(()) => watched.push(folder),
        Err(e) => {
            // A folder of the navigation pane may be gone; a list shows its own error for that.
            if of_lists.contains(&folder) && folder.is_dir() && !std::mem::replace(failure_told, true) {
                filemar_ui_base::notice::error(filemar_i18n::tf!("list.changes_do_not_show", folder.display(), e));
            }
            // Counted from the end of the try: on a hanging share the try itself took the share's timeout.
            failed.push((folder, Instant::now() + FAILED_RETRY));
        }
    }
}

/// Hands the changes to the lists showing the folders – each list merges the entries itself (a list in a
/// background tab re-reads when it is shown again) – and to every window.
fn deliver(changed: Vec<Settled>, cx: &mut App) {
    if changed.is_empty() {
        return;
    }
    let every = cx.try_global::<EveryChange>().map(|e| e.0);
    for Settled { folder, listeners, changed } in changed {
        for listener in listeners {
            (listener.hear)(&changed, cx);
        }
        if let Some(tell) = every {
            tell(&folder, &changed, cx);
        }
    }
}
