//! Folder watcher (`notify`, non-recursive), one per process as a GPUI global: every file list registers the folder
//! it shows ([`FolderWatch::show`]), every window the folders expanded in its navigation pane
//! ([`FolderWatch::watch_for_window`]). This is the one path on which "a folder changed" travels: the lists showing
//! the folder merge the change, and every window hears of it (`Root::folder_contents_changed`) for what it keeps
//! of folders besides the lists. The changed entries of a folder are reported once its events have been quiet
//! for [`DEBOUNCE`], so a burst of changes (copying 1,000 files) is applied in one go. Only the named entries are
//! read again ([`Changed::Entries`]); a full reload ([`Changed::All`]) happens only when the folder itself changed,
//! the watcher lost events, or too much changed. Access events (opening and reading files – including filemar's own
//! thumbnails) are ignored.

use crate::app::Root;
use crate::list::FileList;
use futures::StreamExt as _;
use gpui::{App, BorrowAppContext as _, Global, WeakEntity};
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

const DEBOUNCE: Duration = Duration::from_millis(30);
/// A folder that changes continuously is still updated at least this often.
const MAX_DELAY: Duration = Duration::from_millis(500);
/// More distinct changed entries than this in one batch: reading the folder again is cheaper.
const MAX_ENTRIES: usize = 20_000;

#[derive(Clone)]
pub enum Changed {
    /// These entries of the folder changed, appeared or disappeared.
    Entries(Vec<OsString>),
    /// Read the whole folder again.
    All,
}

enum Event {
    Path(PathBuf),
    /// The watcher lost events: every watched folder may have changed.
    Rescan,
}

struct Dirty {
    folder: PathBuf,
    /// The changed names, each once: a file written continuously sends an event per write, and repeats must
    /// neither allocate nor count towards [`MAX_ENTRIES`].
    entries: HashSet<OsString>,
    all: bool,
    first: Instant,
    last: Instant,
}

/// The folders to watch, for the watcher thread; `of_lists` are those a list shows (a failure there is told).
struct Wanted {
    folders: Vec<PathBuf>,
    of_lists: Vec<PathBuf>,
}

pub struct FolderWatch {
    /// To the thread that owns the OS watcher: adding a watch is I/O (an unreachable share blocks for its
    /// timeout), never done on the UI thread. `None` when the watcher could not be made.
    requests: Option<Sender<Wanted>>,
    rx: Receiver<Event>,
    /// The lists and the folder each shows (empty: nothing to watch).
    lists: Vec<(WeakEntity<FileList>, PathBuf)>,
    /// The windows and the folders expanded in the navigation pane of each.
    windows: Vec<(WeakEntity<Root>, Vec<PathBuf>)>,
    /// Folders asked of the watcher thread (the events of others are ignored).
    watched: Vec<PathBuf>,
    dirty: Vec<Dirty>,
}

/// A settled change: the folder, the lists showing it and what changed.
type Settled = (PathBuf, Vec<WeakEntity<FileList>>, Changed);

impl Global for FolderWatch {}

impl FolderWatch {
    /// The process's watcher, started on first use with the task that delivers the changes.
    fn ensure(cx: &mut App) {
        if cx.has_global::<FolderWatch>() {
            return;
        }
        let (wake_tx, mut wake_rx) = futures::channel::mpsc::unbounded::<()>();
        let (tx, rx) = channel();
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
            for path in event.paths {
                let _ = tx.send(Event::Path(path));
            }
            let _ = wake_tx.unbounded_send(());
        });
        let watcher =
            watcher.map_err(|e| crate::notice::error(filemar_core::tf!("list.changes_folders_do_not", e))).ok();
        let requests = watcher.and_then(|watcher| {
            let (requests, wanted) = channel();
            let thread = std::thread::Builder::new().name("watch".into()).spawn(move || keep_watching(watcher, wanted));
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

    /// `list` now shows `folder` (`None`: nothing, or a folder that cannot be watched: ZIP, virtual).
    pub fn show(list: WeakEntity<FileList>, folder: Option<&filemar_core::place::LocalPath>, cx: &mut App) {
        FolderWatch::ensure(cx);
        cx.update_global::<FolderWatch, _>(|w, _| {
            w.lists.retain(|(l, _)| l.entity_id() != list.entity_id() && l.upgrade().is_some());
            if let Some(folder) = folder {
                w.lists.push((list, folder.to_path_buf()));
            }
            w.sync();
        });
    }

    /// `window` now has `folders` expanded in its navigation pane (all of them, replacing the ones before).
    pub fn watch_for_window(window: WeakEntity<Root>, folders: Vec<PathBuf>, cx: &mut App) {
        FolderWatch::ensure(cx);
        cx.update_global::<FolderWatch, _>(|w, _| {
            w.windows.retain(|(other, _)| other.entity_id() != window.entity_id() && other.upgrade().is_some());
            if !folders.is_empty() {
                w.windows.push((window, folders));
            }
            w.sync();
        });
    }

    /// The list `id` went away (its tab closed).
    pub fn forget(id: gpui::EntityId, cx: &mut App) {
        if cx.has_global::<FolderWatch>() {
            cx.update_global::<FolderWatch, _>(|w, _| {
                w.lists.retain(|(l, _)| l.entity_id() != id);
                w.sync();
            });
        }
    }

    /// Asks the watcher thread to watch exactly the folders of the registered lists and windows (closed windows
    /// and lists that went away are dropped here).
    fn sync(&mut self) {
        let Some(requests) = &self.requests else { return };
        self.windows.retain(|(w, _)| w.upgrade().is_some());
        let mut wanted: Vec<PathBuf> = Vec::with_capacity(self.lists.len());
        let of_lists = self.lists.iter().map(|(_, folder)| folder);
        for folder in of_lists.chain(self.windows.iter().flat_map(|(_, folders)| folders)) {
            if !wanted.contains(folder) {
                wanted.push(folder.clone());
            }
        }
        // Sent even when nothing changed: the thread tries the folders again that could not be watched before.
        self.watched = wanted.clone();
        let of_lists = self.lists.iter().map(|(_, folder)| folder.clone()).collect();
        let _ = requests.send(Wanted { folders: wanted, of_lists });
    }

    fn mark(&mut self, folder: &Path, entry: Option<&OsStr>, now: Instant) {
        let i = match self.dirty.iter().position(|d| d.folder == folder) {
            Some(i) => i,
            None => {
                let entries = HashSet::new();
                let d = Dirty { folder: folder.to_path_buf(), entries, all: false, first: now, last: now };
                self.dirty.push(d);
                self.dirty.len() - 1
            }
        };
        let d = &mut self.dirty[i];
        d.last = now;
        match entry {
            _ if d.all => {}
            Some(name) if d.entries.contains(name) => {}
            Some(name) if d.entries.len() < MAX_ENTRIES => {
                d.entries.insert(name.to_owned());
            }
            _ => {
                d.all = true;
                d.entries = HashSet::new();
            }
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
                    } else if let (Some(parent), Some(name)) = (path.parent(), path.file_name())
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
            let changed = if d.all {
                Changed::All
            } else {
                let mut entries: Vec<OsString> = d.entries.into_iter().collect();
                entries.sort_unstable();
                Changed::Entries(entries)
            };
            let lists = self.lists.iter().filter(|(_, f)| *f == d.folder).map(|(l, _)| l.clone()).collect();
            out.push((d.folder, lists, changed));
        }
        (out, wait)
    }
}

/// The watcher thread: watches the newest wanted folders. A folder that could not be watched is not counted as
/// watched, so the next request tries it again (the limit of watches may have room by then).
fn keep_watching(mut watcher: RecommendedWatcher, requests: Receiver<Wanted>) {
    let mut watched: Vec<PathBuf> = Vec::new();
    // A folder a list shows could not be watched, and the user was told (once: the reason is one for all).
    let mut failure_told = false;
    while let Ok(mut wanted) = requests.recv() {
        while let Ok(newer) = requests.try_recv() {
            wanted = newer;
        }
        for old in &watched {
            if !wanted.folders.contains(old) {
                let _ = watcher.unwatch(old);
            }
        }
        let mut now = Vec::with_capacity(wanted.folders.len());
        for new in wanted.folders {
            if watched.contains(&new) {
                now.push(new);
                continue;
            }
            match watcher.watch(&new, RecursiveMode::NonRecursive) {
                Ok(()) => now.push(new),
                // A folder of the navigation pane may be gone; a list shows its own error for that.
                Err(e) if wanted.of_lists.contains(&new) && new.is_dir() => {
                    if !std::mem::replace(&mut failure_told, true) {
                        crate::notice::error(filemar_core::tf!("list.changes_do_not_show", new.display(), e));
                    }
                }
                Err(_) => {}
            }
        }
        watched = now;
    }
}

/// Hands the changes to the lists showing the folders – each list merges the entries itself (a list in a
/// background tab re-reads when it is shown again, see `FileList::folder_changed`) – and to every window.
fn deliver(changed: Vec<Settled>, cx: &mut App) {
    if changed.is_empty() {
        return;
    }
    let windows: Vec<_> = crate::windows::Windows::get(cx).list.iter().map(|w| w.handle).collect();
    for (folder, lists, what) in changed {
        for list in lists {
            let _ = list.update(cx, |l, cx| l.folder_changed(what.clone(), cx));
        }
        let entries = match &what {
            Changed::Entries(names) => Some(names.as_slice()),
            Changed::All => None,
        };
        for window in &windows {
            let _ = window.update(cx, |root, _, cx| root.folder_contents_changed(&folder, entries, cx));
        }
    }
}
